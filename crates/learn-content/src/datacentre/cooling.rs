//! Lesson 4: cooling: air, liquid, and what limits density.
//!
//! Its figures: one server's air, with its inlet, its heat and its fan
//! speed, the fan power by the cube law and a chip that leaks more when
//! hot; six racks in a row with containment and a blanking-panel gap, by
//! a mixing model; a cold-plate loop from a CDU, with its flow, supply
//! temperature, rack heat and liquid share, and whether its return water
//! is warm enough for a stated heat network; and rack power against what
//! air, a rear door, cold plates and an immersion tank carry.
//!
//! Sources, read on 10 December 2026: NIST Chemistry WebBook, isobaric
//! properties of water at 0.1 MPa (SRD 69); The Engineering ToolBox,
//! "Air - Specific Heat vs. Temperature at Constant Pressure" and "Air -
//! Density, Specific Weight and Thermal Expansion Coefficient"; NVIDIA's
//! DGX B300 User Guide, "Introduction" (last updated 10 November 2026)
//! and DGX GB200 User Guide, "Hardware" (last updated 17 September
//! 2026); ASHRAE TC 9.9's reference card "2021 Equipment Thermal
//! Guidelines for Data Processing Environments" (from the 5th edition,
//! revised and expanded, © 2021 and 2024; a PDF fetched with curl, its
//! text taken from its compressed streams), the source of every class
//! table in the lesson; ebm-papst's North American FAQ ("What are fan laws?"); IBM
//! Documentation, "Environmental design criteria" for the Elastic Storage
//! Server 0009-ESS (last updated 3 September 2020; read through WebFetch,
//! which summarised its table); Lenovo Press LP1601 (SR650 V3, updated 13
//! October 2026) and LP1611 (SR675 V3, updated 8 December 2026); Upsite
//! Technologies' blog "What You Need to Know About ASHRAE's Fifth Edition
//! of Thermal Guidelines" (John Gross, 19 May 2021); DatacenterDynamics,
//! "The common misconceptions of using the ASHRAE thermal guidelines"
//! (with Roger Schmidt and Mark Seymour of ASHRAE TC 9.9); Vertiv's
//! articles "Data center containment strategies for high-density
//! environments" and "How rear door heat exchangers (RDHx) support
//! high-density rack cooling" (Ashok Yadav), both undated; CoolIT
//! Systems' technology page; LUMI's page "Sustainable future"; the
//! LRZ documentation page "Decommisioned CoolMUC-2"; hpc-ch's "Lake Water
//! to Cool Supercomputers at CSCS" (Simone Ulmer, CSCS, 15 November
//! 2011); Forschungszentrum Jülich's JUPITER technical page (last updated
//! 26 June 2026) and effzett's "Innovative Container Concept" (2024);
//! Helmholtz's "JUPITER is Europe's fastest supercomputer" (2025);
//! Asperitas' "Immersion Cooling Technology Explained"; RVO's pages
//! "Warmtenetten" and "Aan de slag met zeerlagetemperatuur warmte- en
//! koudenetten". The two Vertiv articles, LRZ's, DatacenterDynamics',
//! CoolIT's, RVO's "Warmtenetten" and ebm-papst's FAQ were read again
//! on 10 December 2026 for the fact-check's corrections. ASHRAE's web
//! pages other than the card refused this machine (HTTP 403), so the
//! book itself was not read; KNMI's climate normals page drew nothing
//! without a browser; the CSCS fact sheet PDF could not be turned into
//! text here. The laptop output is Run 22 of laptop-runs.md (10
//! December 2026). Every flow, fan power, leakage, recirculated share,
//! limit and network temperature inside a figure that is not named as a
//! vendor's, a standard's or an operator's is the model's.

use std::fmt::Write as _;

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, grouped, pick, slider, toggle};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![cooling()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "cool-air" => Box::new(Air::new(spec)),
        "cool-aisle" => Box::new(Aisle::new(spec)),
        "cool-loop" => Box::new(Loop::new(spec)),
        "cool-density" => Box::new(Density::new(spec)),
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

// The physics every figure shares, with the lesson's stated properties
// (lesson 2's): air at 1.2 kg/m³ and 1 005 J/(kg K), water at 4 180
// J/(kg K) and 1 kg a litre.

const AIR_RHO: f64 = 1.2;
const AIR_CP: f64 = 1005.0;
const WATER_CP: f64 = 4180.0;

/// Cubic metres a second of air that carry `kw` at a rise of `dt` kelvin.
fn air_m3s(kw: f64, dt: f64) -> f64 {
    kw * 1000.0 / (AIR_RHO * AIR_CP * dt)
}

/// CFM in `m3s` cubic metres a second.
fn cfm(m3s: f64) -> f64 {
    m3s * 60.0 / 0.3048_f64.powi(3)
}

/// Litres a minute of water that carry `kw` at a rise of `dt` kelvin.
fn water_lpm(kw: f64, dt: f64) -> f64 {
    kw * 1000.0 / (WATER_CP * dt) * 60.0
}

/// Kelvin rise of water carrying `kw` at `lpm` litres a minute.
fn water_rise(kw: f64, lpm: f64) -> f64 {
    kw * 1000.0 / (lpm / 60.0 * WATER_CP)
}

/// Water's heat per cubic metre and kelvin over air's, with the stated
/// properties.
fn volumetric_ratio() -> f64 {
    WATER_CP * 1000.0 / (AIR_RHO * AIR_CP)
}

// Numbers of the text from the sources.

/// NVIDIA's DGX B300 heat output, BTU an hour, and the watts in one.
const DGX_BTU_H: f64 = 49_476.054;
const W_PER_BTU_H: f64 = 0.293_071_07;
/// CSCS's lake water to its first circuit, litres a second, and its rise.
const LAKE_LPS: f64 = 460.0;
const LAKE_RISE: f64 = 8.0;
/// Asperitas' natural-convection tank: typical cooling, kW, and water
/// flow, nominal and maximum, litres a second.
const TANK_TYPICAL_KW: f64 = 32.0;
const TANK_FLOW: (f64, f64) = (0.5, 1.6);

#[allow(clippy::too_many_lines)]
fn cooling() -> Lesson {
    let dgx_cfm = cfm(air_m3s(14.5, 15.0));
    let rack_m3s = air_m3s(17.0, 15.0);
    let nvl_lpm = water_lpm(120.0, 10.0);
    let best = Air::best_speed(AIR_REF_INLET + 5, 4.0);
    let at_best = Air::state(25.0, 4000.0, best);
    let slowest = Air::min_speed(25, 4.0).unwrap_or(100);
    let at_slowest = Air::state(25.0, 4000.0, slowest);
    let at_full = Air::state(25.0, 4000.0, 100);
    let ref_speed = Air::min_speed(AIR_REF_INLET, 4.0).unwrap_or(100);
    let hot_speed = Air::min_speed(35, 4.0).unwrap_or(100);
    let at_hot = Air::state(35.0, 4000.0, hot_speed);
    Lesson::new("datacentre", "cooling", "Cooling: air, liquid, and what limits density", 50)
    .summary("Work out how much air or water carries a server's or a rack's heat, what a faster fan costs, what ASHRAE's classes and a vendor's inlet limits mean, how containment and a missing blanking panel change a rack's inlet, how a cold-plate loop's flow and supply temperature set its return water, and where air, rear doors, cold plates and immersion each stop.")
    .text(&format!(r##"
Lesson 3 followed the power to the transistors. Every watt of it ends as heat in the room, and the hall must carry it away as fast as it arrives. NVIDIA's guide gives the DGX B300 a "Power consumption" of "14.5 kW" and a "Heat output (BTUs/hr)" of "49,476.054 Max": {} W, the same number in another unit.

**The balance.** Heat carried by a stream of air or water is

    P = ṁ × c × ΔT,   with ṁ = ρ × V

where P is the power, ṁ the mass a second, c the specific heat, ΔT the rise from inlet to outlet, ρ the density and V the volume a second. Lesson 2 used it once, for the DGX B300's 17 K. The properties come from tables: dry air at 1 atm and 20 °C is 1.204 kg/m³ (The Engineering ToolBox's density table) with a specific heat of 1.006 kJ/(kg K) (its specific-heat page, which says 1.006 is "better" than the rough 1.0 for ordinary calculations). The lesson keeps lesson 2's rounded 1.2 kg/m³ and 1 005 J/(kg K): a cubic metre of air carries 1 206 J for each kelvin it warms. Both change with temperature and altitude, so every flow below is "about".

Lesson 2's rack, four model nodes and their switches at 17 kW, needs {} m³/s of air if the air may warm by 15 K: {} CFM, through the front of one rack, every second of every day.
"##,
        whole(DGX_BTU_H * W_PER_BTU_H),
        tidy(rack_m3s, 2),
        whole(cfm(rack_m3s)),
    ))
    .about(
        "airflow",
        "How many CFM of air carry a DGX B300's 14.5 kW if the air may warm by 15 K?",
        dgx_cfm,
        20.0,
        "CFM",
        &format!(
            "About {} CFM. 14 500 W / (1.2 kg/m³ × 1 005 J/(kg K) × 15 K) = {} m³/s; a CFM is 0.3048³ m³ a minute, {} m³/s, so {} m³/s is {} CFM. NVIDIA's own 1 500 CFM (at 70% PWM) is less air, which is why lesson 2 found a rise of 17 K rather than 15.\n\nThe tempting {} CFM divides the cubic metres a second by a cubic foot and forgets that a CFM is a minute's worth, not a second's. Writing c as 1.005 (kJ) instead of 1 005 (J) gives a flow a thousand times too large.",
            whole(dgx_cfm),
            tidy(air_m3s(14.5, 15.0), 3),
            tidy(0.3048_f64.powi(3) / 60.0, 7),
            tidy(air_m3s(14.5, 15.0), 3),
            whole(dgx_cfm),
            tidy(air_m3s(14.5, 15.0) / 0.3048_f64.powi(3), 1),
        ),
    )
    .hint("V = P / (ρ × c × ΔT) in m³/s; then times 60 and divided by 0.3048³.")
    .text(r##"
**Fans.** A server pulls air in at its front and pushes it out at its back, so the racks in a row all face the same way, and neighbouring rows face each other (the hall, below). Its fans must push the air through the server's resistance: the drive cages, heat sinks and cards in the way. A fan's curve says how much pressure it can make at each flow; the server's resistance says how much pressure each flow needs; the fan runs where the two meet. The server's controller, the BMC (lesson 6), sets the fans' speed from its temperature sensors.

How a fan's flow, pressure and power change with its speed are the **fan laws**. ebm-papst, the German fan maker, in its FAQ, calls them equations "used to calculate theoretical operating characteristics (airflow, pressure, and power) at various speeds from measured data of an airmover of similar geometric size": "the volume of airflow (Q) is directly proportional to the rotational speed", "pressure (lowercase p) is proportional to the square ratio of rotational speed", "power (uppercase P) is proportional to the cube ratio of rotational speed". The same FAQ adds that for a speed-controlled fan thinner air, at altitude, lowers the pressure, mass flow and power in proportion to its density while the volume stays: a fan at altitude moves fewer kilograms, so the air warms more. The laws compare one fan with itself at another speed, in the same server (the same resistance curve) and the same air; change the resistance, say by adding a card or a clogged filter, and the fan moves to a new point the laws alone do not give.
"##)
    .number(
        "fanpow",
        "A server's fans must move 20% more air. By the fan laws, how many times their present power do they draw?",
        1.728,
        "times",
        "1.728, about 1.73. Flow goes with speed, so the fans turn 1.2 times as fast; power goes with the cube of speed, 1.2³ = 1.728. A tenth more air costs 1.1³ = 1.33 times the power, and twice the air eight times.\n\nThe tempting 1.44 is the pressure law, the square; the tempting 1.2 takes power to follow flow. The cube is why fan power grows so fast in a hot hall, and why a slightly warmer inlet costs more than it seems: the next figure shows how much.",
    )
    .hint("Flow ∝ speed; power ∝ speed³.")
    .text(r##"
**How warm may the inlet be?** ASHRAE's Technical Committee 9.9 publishes the *Thermal Guidelines for Data Processing Environments*, the reference the industry designs to. Its classes here are from ASHRAE's reference card for the 5th edition (2021, revised 2024), which prints the book's tables; the book itself was not read. The allowable inlet temperatures: **A1** 15 to 32 °C, **A2** 10 to 35 °C, **A3** 5 to 40 °C, **A4** 5 to 45 °C, and one **recommended** range for all four, 18 to 27 °C. The 5th edition added **H1**, for high-density air-cooled servers, at the maker's discretion: a recommended 18 to 22 °C and an allowable 15 to 25 °C. Vendors reprint them: IBM's documentation for one of its storage servers ("Environmental design criteria", last updated 3 September 2020, before the 5th edition) gives the same A1 to A4 and 18 to 27 °C; Lenovo's product guide for its SR650 V3 (LP1601, 13 October 2026) gives the same A2, A3 and A4, and prints H1 as 5 to 25 °C, a lower bound the card does not have; and Upsite's account of the 5th edition, by John Gross, a voting member of TC 9.9 (19 May 2021), says H1 was added for "high density applications", with the card's tops of 22 and 25 °C.

The two ranges mean different things. Roger Schmidt and Mark Seymour of TC 9.9, in DatacenterDynamics: allowable envelopes "are where IT manufacturers test their equipment to verify full operation and that it will function within those environmental boundaries", and "power and thermal management features may be triggered within the allowable range to ensure there are no thermal excursions outside the capability of the ITE under extreme load conditions": a server inside its class may still slow itself down. Recommended envelopes were chosen for reliability, the power the equipment draws when warm, noise, and "a buffer for short-term excursions into the allowable envelopes"; "If different environmental envelopes are used just be aware of the warranty requirements of the servers related to the environmental conditions". So a server's warranty has environmental requirements of its own, to be read beside its class. NVIDIA gives the DGX B300 an inlet of "10 °C - 35 °C (50˚F - 95˚F)", A2's range. Lenovo's SR675 V3 (LP1611), the reference behind the course's model node, "complies with ASHRAE Class A2", and warns that with its four-GPU H100 board above 30 °C "the GPUs may be instructed by the system to enter an emergency power reduction state": a limit of the machine, tighter than its class.
"##)
    .figure(
        fig("cool-air"),
        &format!(
            "One server as a model, at the model node's 4 kW to start. The model's: its fans move up to 0.4 m³/s ({} CFM) at full speed and draw {} W there, flow following speed and power its cube; the hottest chip sits above the outlet air by a heat sink's rise of 20 K at full flow, the same at every heat (the model's simplification; a real sink's rise grows with its chip's power), growing as the flow falls (as flow to the power −0.8); the chip's limit is 85 °C; and the server's draw rises by 0.4% for each kelvin its chip runs above 60 °C, the leakage of hot silicon. The fans' own power heats the air too. Set the inlet, the server's heat at 60 °C, and the fan speed.",
            whole(cfm(AIR_V_MAX)),
            whole(AIR_FAN_MAX_W),
        ),
    )
    .goal(
        "double",
        "With 4 kW, raise the inlet from 20 °C until the slowest fan speed that holds the chip at 85 °C draws at least twice the fan power it draws at 20 °C, and set the fans to that speed.",
        fig("cool-air"),
        "heat=4&doubled=1&held=1",
        &format!(
            "32 °C, at {}%. At 20 °C the slowest speed that holds 85 °C is {ref_speed}%, {} W of fans; at 31 °C it is {}%, {} W ({} times); at 32 °C {}%, {} W, {} times. Fan power goes with the cube of speed, so doubling it takes only 2^(1/3) = 1.26 times the speed: from {ref_speed}% to {}% or more. Twelve kelvin of warmer inlet is all it takes, because each kelvin taken off the air's room to warm must be made up by more flow. In the model the doubling inlet is 32 °C for every heat from 1.5 to 7 kW and at 8 kW, and 33 °C at 1 kW and 7.5 kW.\n\nIf fan power followed speed, doubling would need {}%, which no inlet up to 45 °C asks of 4 kW in this model (45 °C needs {}%). The cube is the reason a hall kept at the top of its class pays in fan power; the model node at the DGX B300's top inlet of 35 °C needs {hot_speed}% and its air leaves at {} °C.",
            Air::min_speed(32, 4.0).unwrap_or(0),
            tidy(Air::fan_w(ref_speed), 1),
            Air::min_speed(31, 4.0).unwrap_or(0),
            tidy(Air::fan_w(Air::min_speed(31, 4.0).unwrap_or(0)), 1),
            tidy(Air::fan_w(Air::min_speed(31, 4.0).unwrap_or(0)) / Air::fan_w(ref_speed), 2),
            Air::min_speed(32, 4.0).unwrap_or(0),
            tidy(Air::fan_w(Air::min_speed(32, 4.0).unwrap_or(0)), 1),
            tidy(Air::fan_w(Air::min_speed(32, 4.0).unwrap_or(0)) / Air::fan_w(ref_speed), 2),
            tidy(f64::from(ref_speed) * 2_f64.cbrt(), 1),
            2 * ref_speed,
            Air::min_speed(45, 4.0).unwrap_or(0),
            tidy(at_hot.outlet, 0),
        ),
    )
    .hint("Fan power is the cube of speed: doubling it needs 1.26 times the speed. Watch the readout's ratio as you step the inlet.")
    .goal(
        "lowest",
        "Now at 25 °C and 4 kW, find the fan speed that keeps the chip at or below 85 °C with the lowest total power, server and fans together.",
        fig("cool-air"),
        "heat=4&inlet=25&lowest=1",
        &format!(
            "{best}%: {} W in all, {} W of it fans, with the chip at {} °C. The slowest speed that holds the limit, {slowest}%, costs {} W: its fans take only {} W, but its chip at {} °C leaks, so the server draws {} W more while the fans save {} W. Full speed costs {} W. In the model the best speed is 75 or 76% at every inlet from 10 to 45 °C with 4 kW, always faster than the slowest that holds the limit (the chip at best speed runs from {} °C at a 10 °C inlet to {} °C at 45 °C): what sets it is the trade of the fans' cube against the leakage.\n\nAnd the 75% is the leakage's number, the model's 0.4% of the whole server's draw a kelvin. At 25 °C and 4 kW, with 0.2% a kelvin the best speed would be {}%, with 0.6% {}%; with none, the slowest speed that holds the limit, {}% (less than the {slowest}% the 0.4% needs, because the leak adds heat), would also be the cheapest. The tempting answer is that slowest speed, from counting only the fans' power: right only where a chip's draw does not depend on its temperature. A real server's leakage is its makers' to measure.",
            whole(at_best.total),
            whole(at_best.fan),
            tidy(at_best.chip, 1),
            whole(at_slowest.total),
            whole(at_slowest.fan),
            tidy(at_slowest.chip, 1),
            whole(at_slowest.it - at_best.it),
            whole(at_best.fan - at_slowest.fan),
            whole(at_full.total),
            tidy(Air::state(10.0, 4000.0, Air::best_speed(10, 4.0)).chip, 0),
            tidy(Air::state(45.0, 4000.0, Air::best_speed(45, 4.0)).chip, 0),
            Air::best_speed_leaking(25, 4.0, 0.002),
            Air::best_speed_leaking(25, 4.0, 0.006),
            Air::min_speed_leaking(25, 4.0, 0.0).unwrap_or(100),
        ),
    )
    .hint("Step the speed up from the slowest that holds the limit and watch the total, not the fans alone.")
    .text(r##"
**What a machine's sensors look like.** On this course's server, a cloud virtual machine, there are none: `ls /sys/class/thermal /sys/class/hwmon` (10 December 2026) shows an empty `hwmon` and, in `thermal`, only cooling devices, 24 of type `PCIe_Port_Link_Speed` and 2 `Processor`, with no thermal zone. That is why every temperature in this lesson's figures is a model's. The laptops have real sensors. On laptoptwo (Run 22), excerpted (`...` marks commands and lines left out):

```
...
$ grep . /sys/class/thermal/thermal_zone*/type /sys/class/thermal/thermal_zone*/temp
/sys/class/thermal/thermal_zone0/type:pch_cannonlake
/sys/class/thermal/thermal_zone1/type:iwlwifi_1
/sys/class/thermal/thermal_zone2/type:x86_pkg_temp
/sys/class/thermal/thermal_zone0/temp:50000
/sys/class/thermal/thermal_zone1/temp:42000
/sys/class/thermal/thermal_zone2/temp:57000
...
$ grep . /sys/class/hwmon/hwmon*/name
/sys/class/hwmon/hwmon0/name:ACAD
/sys/class/hwmon/hwmon1/name:BAT1
/sys/class/hwmon/hwmon2/name:pch_cannonlake
/sys/class/hwmon/hwmon3/name:iwlwifi_1
/sys/class/hwmon/hwmon4/name:coretemp
...
$ nvidia-smi --query-gpu=temperature.gpu,fan.speed --format=csv
temperature.gpu, fan.speed [%]
43, [N/A]
```

Temperatures are in thousandths of a degree: `x86_pkg_temp` at 57000 is the processor package at 57 °C. Each zone also has **trip points**, the temperatures at which the kernel or the firmware acts: laptopthree's zone `SEN1` has a `critical` trip at 103050, `hot` at 100050 and `passive` at 80050; the package zones' `passive` trips on both Intel laptops read -274000, unset. laptopone's AMD processor has no thermal zone at all, only `k10temp`'s `Tctl` under hwmon. `lm-sensors` is not installed on any of them. Of the three, only laptopthree, the ThinkPad, shows a fan (`thinkpad`'s `fan1_input`), and the Nvidia GPUs of laptopone and laptoptwo report `[N/A]` for fan speed (laptopthree has none).

Then a 20-second busy loop on every core, with the processor's temperature and the fan read every 2 s. laptopthree, excerpted (`...` marks lines left out; the time is seconds since the script began):

```
...
  8.1 s  before  temp_mC=33000  fan_rpm=0
 10.1 s  load  temp_mC=36000  fan_rpm=0
 12.1 s  load  temp_mC=97000  fan_rpm=0
 14.2 s  load  temp_mC=97000  fan_rpm=0
 16.2 s  load  temp_mC=98000  fan_rpm=0
 18.2 s  load  temp_mC=97000  fan_rpm=0
 20.3 s  load  temp_mC=66000  fan_rpm=0
...
 28.5 s  load  temp_mC=64000  fan_rpm=0
# load exit status 0
 30.5 s  after  temp_mC=51000  fan_rpm=0
...
 58.8 s  after  temp_mC=40000  fan_rpm=0
```

The package went up 61 K in 2 s and came back down 13 K within 2 s of the load ending. The fan read 0 rpm throughout, and `/proc/acpi/ibm/fan` said `speed: 0`, `level: auto`: whether it never turned or its reading is wrong, nothing read here says. The fall to 66 °C while the load still ran was not explained by anything read in this run. laptoptwo's package went from 48 to 93 °C and was still rising when the load ended; laptopone's `Tctl` rose from 44.4 to 74.0 °C and took 30 s to fall to 49.6. My reading: a die has little mass, so it heats in seconds, which is why a server's fans must answer its sensors within seconds; a hall's air and water hold far more heat and change over minutes. Reading a GPU's thermal throttling and deciding what to do about it is *GPU health*'s.
"##)
    .text(r##"
**The hall.** Rows of racks face each other in pairs: fronts towards a **cold aisle**, where the cooled air arrives, backs towards a **hot aisle**, where the exhaust leaves. **CRAH** units (computer room air handlers) draw the warm air back, cool it across coils of **chilled water**, and blow it out again; the chilled water is cooled by chillers, or, when the outside is cold enough, by the outside air or water alone: **free cooling**. LUMI's page on its hall in Kajaani: "Free cooling is possible all year round". Lesson 3's PUE is where the chillers' electricity shows up.

Air that leaves a server and comes back to a server's front unmixed is **recirculation**: it warms the inlet. Cold air that returns to the CRAH without passing through any server is **bypass**: it was cooled for nothing. Vertiv's article on containment: "By minimizing bypass airflow, the mix of hot and cold air at random, and recirculation, the IT room can support higher rack densities, support more consistent inlet temperatures". **Containment** walls one aisle off with doors and a roof: hot aisle containment uses "enclosed spaces around server exhaust areas to channel hot air directly to cooling systems", cold aisle containment "encloses server intake areas using side panels and overhead barriers". **Blanking panels** close the empty units in a rack's front; without them, the exhaust finds the hole and comes back in through the rack itself.
"##)
    .figure(
        fig("cool-aisle"),
        "Six racks in a row as a model, each lesson 2's 17 kW, their air warming by 17 K (lesson 2's DGX B300 rise, here the model's for every rack), fed from the CRAH at the supply temperature you set. The model's mixing: each rack's inlet takes a share r of its own exhaust and the rest from the supply, so its inlet is the supply plus r × 17 / (1 − r) K, perfectly mixed. Without containment r is 15% at the two end racks and 8% in the middle; with containment 2% everywhere; an open gap in a rack's front adds 4% to that rack for each empty unit, contained or not. Bypass is not modelled. A1's allowable top of 32 °C and the recommended top of 27 °C are ASHRAE's, from its reference card. Press a rack, or pick it, to move the gap there.",
    )
    .goal(
        "gap",
        "Leave a gap in one rack's front large enough to push that rack's inlet past A1's allowable 32 °C.",
        fig("cool-aisle"),
        "gaps=1&over=1",
        &format!(
            "With the supply at 22 °C and no containment: a gap of 6 U in an end rack ({} °C) or 8 U in a middle one ({} °C); 5 U at an end gives {} °C and 7 U in the middle {} °C. With containment on, 9 U in any rack ({} °C). Warmer supply needs a smaller gap: at 27 °C, 2 U at an end without containment; colder needs more: at 18 °C with containment, no gap up to 10 U is enough. The end racks start worse in the model because, by the usual explanation, exhaust wraps round the ends of the row more easily; their share is the model's, not a measurement.\n\nThe tempting move is to switch containment on and expect it to save the rack. Containment cuts the mixing over and round the racks, but a hole in a rack's own front lets its exhaust straight back in, and in this model it adds the same share contained or not: on top of containment's 2% instead of the open row's 8 or 15%, which is why the contained rack needs 9 U against 6 to 8 U open. A blanking panel costs little; the rack behind a missing one runs outside its class.",
            tidy(Aisle::inlet_of(false, 22, true, 0, 6), 1),
            tidy(Aisle::inlet_of(false, 22, false, 2, 8), 1),
            tidy(Aisle::inlet_of(false, 22, true, 0, 5), 1),
            tidy(Aisle::inlet_of(false, 22, false, 2, 7), 1),
            tidy(Aisle::inlet_of(true, 22, false, 2, 9), 1),
        ),
    )
    .hint("Move the gap to an end rack and widen it a unit at a time.")
    .text(&format!(r##"
**Why liquid.** Water at 30 °C is 995.65 kg/m³ with a specific heat of 4.1798 kJ/(kg K) (NIST's WebBook, at 0.1 MPa); the lesson takes 1 kg a litre and 4 180 J/(kg K), as lesson 2 did. Per cubic metre and kelvin, water then carries 4 180 000 J against air's 1 206 J. And per kilogram water carries {} times what air does, so the same heat needs about a quarter of the mass a second.

Lake Lugano shows the scale. CSCS, the Swiss national supercomputing centre, pumps lake water from 45 m deep at 6 °C: "460 litres will go to CSCS for cooling purposes", the water "has been heated up by eight degrees" after its first circuit, and "the cold water pipe is designed to cool supercomputers of up to 14 megawatts on the first cooling circuit" (hpc-ch, 15 November 2011, by CSCS's Simone Ulmer). By the balance, 460 L/s warming by 8 K carry {} MW; 14 MW at that flow is a rise of {} K. The water "must never exceed 25 degrees Celsius" when it goes back to the lake.
"##,
        tidy(WATER_CP / AIR_CP, 2),
        tidy(LAKE_LPS * WATER_CP * LAKE_RISE / 1e6, 1),
        tidy(14e6 / (LAKE_LPS * WATER_CP), 1),
    ))
    .about(
        "ratio",
        "With the lesson's properties (air 1.2 kg/m³ and 1 005 J/(kg K), water 1 000 kg/m³ and 4 180 J/(kg K)), how many times more heat does a cubic metre of water carry than a cubic metre of air, for the same rise?",
        volumetric_ratio(),
        60.0,
        "times",
        &format!(
            "About {} times: 1 000 × 4 180 = 4 180 000 J/(m³ K) for water against 1.2 × 1 005 = 1 206 J/(m³ K) for air. With NIST's water at 30 °C (995.65 kg/m³, 4 179.8 J/(kg K)) and The Engineering ToolBox's air at 20 °C (1.204 kg/m³, 1 006 J/(kg K)) it is {}: the round 3 500 either way. So a pipe a few centimetres across does the work of a duct the size of a rack's front.\n\nThe tempting {} compares specific heats per kilogram and forgets that a cubic metre of water weighs over 800 times a cubic metre of air; the tempting 833 compares densities and forgets the heat.",
            whole(volumetric_ratio()),
            whole(995.65 * 4179.8 / (1.204 * 1006.0)),
            tidy(WATER_CP / AIR_CP, 2),
        ),
    )
    .hint("Multiply each density by its specific heat, then divide.")
    .text(&format!(r##"
**Liquid, three ways.** A **rear-door heat exchanger** replaces a rack's back door with a water coil. Vertiv: "Passive RDHx units rely entirely on the airflow generated by the server's internal fans", while active ones add "integrated fans to assist in pulling exhaust air through the heat exchanger"; it gives "around 20 kW" as where "conventional air cooling begins to reach its practical limits", and rear doors "rack densities ranging from 20 to 80kW". Its article on containment gives other ranges, "By estimated averages", for "a high-density ready design": "20–30 kW per rack in air-cooled rows", "35–50 kW with RDHXs, and" "Up to 100–130 kW in liquid or hybrid AI deployments". The servers stay air-cooled: the door only takes the heat out of their exhaust before it reaches the room.

**Cold plates** put the liquid on the chips. NVIDIA's NVL72: "The compute trays are cooled by liquid that runs up and down the rack through manifolds, then through the cold plates that are attached to the CPUs and the GPUs in the tray. The rest of the components like networking and storage devices are air cooled". The rack's loop is fed by a **CDU**, a coolant distribution unit: CoolIT, which makes them: "CoolIT CDUs are the heart of a DLC system, delivering coolant at precise flow rates and pressures to maintain optimal chip temperatures." The CDU's heat exchanger keeps the clean rack loop apart from the building's **facility water**, which carries the heat out to chillers, dry coolers or a heat network. NVIDIA's GB200 guide gives no coolant flow, temperature or split between liquid and air; lesson 2's model took 85% to the liquid, and this lesson keeps that.

ASHRAE has classes for the facility water too, named by the most the water supplied to the equipment may be: the card gives **W17**, **W27**, **W32**, **W40** and **W45** at 17, 27, 32, 40 and 45 °C, and **W+** above 45 °C, with 2 °C the least for all; W17 and W27 typically with chillers and a cooling tower, W32 and W40 typically without chillers in most places, W45 and W+ typically without. Upsite: the 5th edition renamed W1 to W5 "based on their upper temperature limit", and compliance with a class means "full, unthrottled operation of the ITE at all temperatures within the respective W-class". Warm water is what European centres have built on. LRZ, the Leibniz Supercomputing Centre, ran CoolMUC-2 until December 2024, with "the same processor and cooling technology as SuperMUC Phase 2"; its documentation gives an inlet temperature range for water cooling of "30 … 50 °C", a rise of "4 … 6 °C" and "97%" of its waste heat to the water; its adsorption chillers turned "an average of 120 kW of waste heat at 45°C" into "approximately 50 kW of cooling at 21°C", and LRZ gives the whole system a coefficient of performance of 12: "1 kW of electrical energy had to be expended for every 12 kW of cooling capacity". Jülich's JUPITER "is warm-water-cooled, using the BullSequana XH3000 blade and rack design" (its technical page), and in effzett (2024): "The water heats up from 36 to over 40 degrees Celsius". The NVL72's 120 kW at a rise of 10 K need {} L/min.
"##,
        tidy(nvl_lpm, 1),
    ))
    .about(
        "water",
        "How many litres of water a minute carry an NVL72's 120 kW if the water may warm by 10 K?",
        nvl_lpm,
        2.0,
        "L/min",
        &format!(
            "About {} L/min. 120 000 W / (4 180 J/(kg K) × 10 K) = {} kg/s, a litre a kilogram, times 60. In air at a 15 K rise the same 120 kW would be {} m³/s, {} CFM.\n\nThe tempting {} L/min forgets the 60 and gives litres a second, not a minute; the tempting {} uses 4.18 (kJ) with watts and is a thousand times too much. If only lesson 2's 85% goes to the liquid, the flow for 10 K is {} L/min, and the other 18 kW still need the room's air.",
            tidy(nvl_lpm, 0),
            tidy(120_000.0 / (WATER_CP * 10.0), 2),
            tidy(air_m3s(120.0, 15.0), 2),
            whole(cfm(air_m3s(120.0, 15.0))),
            tidy(nvl_lpm / 60.0, 2),
            whole(nvl_lpm * 1000.0),
            tidy(water_lpm(102.0, 10.0), 0),
        ),
    )
    .hint("ṁ = P / (c × ΔT) in kg/s; a kilogram is a litre; then a minute is 60 s.")
    .figure(
        fig("cool-loop"),
        "One rack's cold-plate loop from a CDU as a model, starting at the NVL72's 120 kW with lesson 2's 85% to the liquid. The model's: water at 4 180 J/(kg K) and 1 kg a litre, perfectly mixed, the return temperature the supply plus the liquid's heat over flow × specific heat; the rest of the heat goes to the room's air; the CDU's exchanger, pumps and losses are left out, so the facility water is taken at the rack loop's temperatures. The supply stops at 45 °C, W45's top, and the design rise is 10 K (both the model's). The heat network is the model's too: one that takes water at 50 °C or more without a heat pump, between RVO's conventional networks, which feed ordinary heating at 90–70 °C (lower is possible, RVO adds), and its very-low-temperature ones below 30 °C.",
    )
    .goal(
        "flow",
        "Put all 120 kW into the liquid and find the lowest flow that keeps its rise at or below 10 K.",
        fig("cool-loop"),
        "heat=120&share=100&dt_ok=1&least=1",
        &format!(
            "173 L/min. 120 kW at 10 K needs {} L/min; the slider's whole litres give {} K at 172 and {} K at 173. Each litre a minute less adds to the rise: at 120 L/min it is {} K.\n\nThe tempting 147 L/min keeps the 85% share: it holds the rise at {} K, but carries only 102 kW, and leaves 18 kW to the air. And 172 rounds the 172.25 down: a flow just short of what the heat needs is a rise just over the limit, which is why a CDU is sized with margin, not to the litre.",
            tidy(nvl_lpm, 2),
            tidy(water_rise(120.0, 172.0), 2),
            tidy(water_rise(120.0, 173.0), 2),
            tidy(water_rise(120.0, 120.0), 1),
            tidy(water_rise(102.0, 147.0), 2),
        ),
    )
    .hint("Set the liquid share to 100%, then step the flow down until the rise passes 10 K.")
    .goal(
        "reuse",
        "Make the return water warm enough for the model's 50 °C heat network without a heat pump, with the liquid's rise at or below 10 K.",
        fig("cool-loop"),
        "ret_ok=1&dt_ok=1",
        &format!(
            "Any supply of 40 °C or more, with a flow that makes the rise at least 50 °C minus the supply and at most 10 K: for example 41 °C at 147 L/min with lesson 2's 102 kW in the liquid (return {} °C), or 45 °C, W45's top, at the same flow ({} °C). Since the return is at most 10 K above the supply, no supply below 40 °C can reach 50 °C in this model, whatever the flow or heat. At 40 °C it takes a rise of exactly 10 K, as at 110 kW, 95% and 150 L/min.\n\nThe tempting move is to cut the flow until the return is hot enough: at a supply of 30 °C, 50 L/min would bring 102 kW back at {} °C. But that rise is {} K across the cold plates, and the chips sit at the hot end of it. Warm supply water is the clean way, and it is what JUPITER's 36 to over 40 °C and CoolMUC-2's 30 to 50 °C are. Even W45's 45 °C plus 10 K is 55 °C, short of the 90–70 °C at which RVO's conventional networks feed ordinary heating (lower is possible, RVO adds): in this model, such a network still needs a heat pump.",
            tidy(41.0 + water_rise(102.0, 147.0), 2),
            tidy(45.0 + water_rise(102.0, 147.0), 2),
            tidy(30.0 + water_rise(102.0, 50.0), 0),
            tidy(water_rise(102.0, 50.0), 0),
        ),
    )
    .hint("The return is the supply plus the rise, and the rise may not pass 10 K.")
    .text(&format!(r##"
**Immersion** puts the whole server in a liquid that does not conduct. Asperitas, in Amsterdam, builds tanks in which the dielectric liquid circulates by "Perpetual Natural Convection" or "Direct Forced Convection". Its natural-convection tank: "Cooling capacity Typical 32kW", "Circulation method Natural convection, no pumps", "Liquid product Shell S5X hydrocarbon", "Water input (depends on IT) Typical 35°C to 45°C", "Water flow rate Nominal 0.5l/s, maximum 1.6l/s overall", "Heat rejection efficiency >98%". By the balance, 32 kW in 0.5 L/s of water is a rise of {} K, and at 1.6 L/s {} K. Its forced-convection tank: "Cooling capacity Up to 60kW (5kW/U)". This is **single-phase** immersion: the liquid stays liquid. **Two-phase** immersion lets the liquid boil on the chips and condense on a coil above; no page read for this lesson described one, so it is only named here.

**Heat reuse.** LUMI's heat warms Kajaani through its district network, and JUPITER's "thermal energy can be used via a heat exchanger to supply heating systems on campus" (effzett); Helmholtz writes that JUPITER "will be integrated into the Jülich campus heating network". Lesson 3 showed what reuse does to PUE and named the WUE, water's own measure, and the EU's reporting rule; they are not repeated here. Warmer water is worth more because a network can take it as it is: the colder it is, the more a heat pump must lift it, and the heat pump's electricity is what raised LUMI's PUE from 1.04 to 1.24.
"##,
        tidy(TANK_TYPICAL_KW * 1000.0 / (TANK_FLOW.0 * WATER_CP), 1),
        tidy(TANK_TYPICAL_KW * 1000.0 / (TANK_FLOW.1 * WATER_CP), 1),
    ))
    .figure(
        fig("cool-density"),
        "A rack's power against four ways to cool it, each with the model's limit: air to 20 kW (the model's, from Vertiv's rear-door article, \"around 20 kW\", and the course's hall's limit; its containment article's 20–30 kW for air-cooled rows starts at the same 20); a rear door to 80 kW (the model's, the top of the rear-door article's \"20 to 80kW\", taken because that article is about rear doors; the containment article's 35–50 kW is its estimated average for a whole design); cold plates with 85% to the liquid (lesson 2's model), whose remaining air must stay within air's 20 kW; and immersion in one tank of Asperitas' forced-convection kind, up to 60 kW. The flows are the balance's: air at a 15 K rise, water at 10 K. Real limits depend on the product, the hall and its water; these are the model's. Pick a technology and set the rack's power.",
    )
    .goal(
        "nvl72",
        "Set the rack to the NVL72's 120 kW and pick the first technology in the list that carries it.",
        fig("cool-density"),
        "kw=120&first=1",
        &format!(
            "Cold plates. Air stops at 20 kW and the rear door at 80 kW; cold plates take 102 kW to the liquid and leave {} kW to the air, within its 20 kW. In this model each rack size has one first technology: air from 5 to 20 kW, the rear door from 21 to 80 kW, cold plates from 81 to {} kW, and nothing of the four above that: at {} kW the cold plates' 15% is {} kW of air, too much for the room.\n\nThe tempting answer is immersion, the most liquid of the four. But the tank in the model is one product's, up to 60 kW: immersion is limited by the tank, not by physics, and a rack of 120 kW would need two. And the NVL72 is what NVIDIA built: cold plates, with networking and storage left to the air.",
            tidy(120.0 * (1.0 - PLATE_SHARE), 0),
            Density::plate_max(),
            Density::plate_max() + 1,
            tidy(f64::from(Density::plate_max() + 1) * (1.0 - PLATE_SHARE), 2),
        ),
    )
    .hint("Air stops at 20 kW. How much air does each technology still need at 120 kW?")
    .text(
        "**What you can do now**

- Size the air or the water for a server or a rack from P = ṁ × c × ΔT, in m³/s, CFM and L/min, and say why water carries about 3 500 times what air does per cubic metre.
- Say what 20% more air costs in fan power, and why a warmer inlet or the slowest fan speed is not the cheapest.
- Read ASHRAE's A, H and W classes, tell allowable from recommended, and compare a machine's own inlet limit and its warranty's requirements with them.
- Explain recirculation, bypass, containment and a missing blanking panel, and predict a rack's inlet by a mixing balance.
- Size a cold-plate loop's flow, set its supply for a given return, and say when the heat is warm enough to reuse.
- Say where air, rear doors, cold plates and immersion each stop, and read a laptop's thermal zones, trip points and fans.

Next: putting it in racks.",
    )
}

// One server's air: cool-air.

/// The inlet the fan-power comparison starts from, °C.
const AIR_REF_INLET: u32 = 20;
/// Flow at full fan speed, m³/s, and the fans' power there, W (the model's).
const AIR_V_MAX: f64 = 0.4;
const AIR_FAN_MAX_W: f64 = 400.0;
/// The heat sink's rise over the outlet air at full flow, K, the same at
/// every heat (the model's).
const AIR_SINK_K: f64 = 20.0;
/// The chip's limit, °C (the model's).
const AIR_CHIP_LIMIT: f64 = 85.0;
/// The server's draw rises by this share for each kelvin its chip runs
/// above `AIR_LEAK_REF` (the model's).
const AIR_LEAK: f64 = 0.004;
const AIR_LEAK_REF: f64 = 60.0;

/// One server's air at some setting.
#[derive(Clone, Copy, Debug)]
struct AirState {
    flow: f64,
    fan: f64,
    it: f64,
    total: f64,
    outlet: f64,
    chip: f64,
}

/// One server: inlet, heat and fan speed.
#[derive(Clone, Debug)]
pub struct Air {
    inlet: u32,
    /// Heat at 60 °C in half kilowatts.
    halves: u32,
    speed: u32,
}

impl Air {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            inlet: stop(spec.number("inlet", 25.0), 10, 45),
            halves: stop(spec.number("heat", 4.0) * 2.0, 2, 16),
            speed: stop(spec.number("speed", 50.0), 20, 100),
        }
    }

    fn heat_kw(&self) -> f64 {
        f64::from(self.halves) / 2.0
    }

    fn fan_w(speed: u32) -> f64 {
        AIR_FAN_MAX_W * (f64::from(speed) / 100.0).powi(3)
    }

    /// The balance at `inlet` °C, `heat` W at 60 °C and `speed` percent,
    /// with the model's leakage.
    fn state(inlet: f64, heat: f64, speed: u32) -> AirState {
        Self::state_leaking(inlet, heat, speed, AIR_LEAK)
    }

    /// The balance with a leakage of `leak` of the draw a kelvin: the
    /// chip's temperature and the server's draw depend on each other, so
    /// they are solved together (both are linear in the other).
    fn state_leaking(inlet: f64, heat: f64, speed: u32, leak: f64) -> AirState {
        let s = f64::from(speed) / 100.0;
        let flow = AIR_V_MAX * s;
        let fan = Self::fan_w(speed);
        let a = 1.0 / (AIR_RHO * AIR_CP * flow);
        let sink = AIR_SINK_K * s.powf(-0.8);
        let chip = (inlet + sink + a * (heat - AIR_LEAK_REF * heat * leak + fan))
            / (1.0 - a * heat * leak);
        let it = heat * (1.0 + leak * (chip - AIR_LEAK_REF));
        AirState {
            flow,
            fan,
            it,
            total: it + fan,
            outlet: inlet + a * (it + fan),
            chip,
        }
    }

    fn holds(inlet: u32, kw: f64, speed: u32, leak: f64) -> bool {
        Self::state_leaking(f64::from(inlet), kw * 1000.0, speed, leak).chip
            <= AIR_CHIP_LIMIT + 1e-9
    }

    /// The slowest whole percent that holds the chip's limit.
    fn min_speed(inlet: u32, kw: f64) -> Option<u32> {
        Self::min_speed_leaking(inlet, kw, AIR_LEAK)
    }

    fn min_speed_leaking(inlet: u32, kw: f64, leak: f64) -> Option<u32> {
        (20..=100).find(|&s| Self::holds(inlet, kw, s, leak))
    }

    /// The speed that holds the limit with the lowest total power.
    fn best_speed(inlet: u32, kw: f64) -> u32 {
        Self::best_speed_leaking(inlet, kw, AIR_LEAK)
    }

    fn best_speed_leaking(inlet: u32, kw: f64, leak: f64) -> u32 {
        let total = |s: u32| Self::state_leaking(f64::from(inlet), kw * 1000.0, s, leak).total;
        (20..=100)
            .filter(|&s| Self::holds(inlet, kw, s, leak))
            .min_by(|&a, &b| total(a).total_cmp(&total(b)))
            .unwrap_or(100)
    }

    /// The fans' needed power at `inlet` over their needed power at the
    /// reference inlet.
    fn ratio(inlet: u32, kw: f64) -> Option<f64> {
        let base = Self::min_speed(AIR_REF_INLET, kw)?;
        let now = Self::min_speed(inlet, kw)?;
        Some(Self::fan_w(now) / Self::fan_w(base))
    }

    /// The first inlet above the reference at which the needed fan power
    /// is at least twice the reference's (or the limit cannot be held).
    fn doubling_inlet(kw: f64) -> Option<u32> {
        (AIR_REF_INLET + 1..=45).find(|&t| Self::ratio(t, kw).is_none_or(|r| r >= 2.0))
    }

    fn now(&self) -> AirState {
        Self::state(f64::from(self.inlet), self.heat_kw() * 1000.0, self.speed)
    }
}

impl Figure for Air {
    fn size(&self) -> (u32, u32) {
        (400, 280)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let s = self.now();
        let over = s.chip > AIR_CHIP_LIMIT + 1e-9;
        // The server, side on: air in at the front, out at the back.
        svg.text((8.0, 16.0), "lf-small lf-bold", "Front");
        svg.text((392.0, 16.0), "lf-small lf-bold lf-end", "Back");
        svg.rect((70.0, 26.0, 260.0, 96.0), 6.0, "lf-box");
        svg.arrow((10.0, 74.0), (66.0, 74.0), "lf-line");
        svg.text(
            (38.0, 64.0),
            "lf-mid lf-small",
            &format!("{} °C", self.inlet),
        );
        svg.arrow((334.0, 74.0), (390.0, 74.0), "lf-line");
        svg.text(
            (362.0, 64.0),
            "lf-mid lf-small",
            &format!("{} °C", tidy(s.outlet, 1)),
        );
        svg.rect((82.0, 44.0, 70.0, 60.0), 4.0, "lf-c1");
        svg.text((117.0, 70.0), "lf-mid lf-small lf-bold", "Fans");
        svg.text(
            (117.0, 88.0),
            "lf-mid lf-small",
            &format!("{}%", self.speed),
        );
        svg.rect(
            (200.0, 44.0, 116.0, 60.0),
            4.0,
            if over { "lf-fill-bad" } else { "lf-c2" },
        );
        svg.text((258.0, 66.0), "lf-mid lf-small lf-bold", "Hottest chip");
        svg.text(
            (258.0, 86.0),
            if over {
                "lf-mid lf-small lf-bad"
            } else {
                "lf-mid lf-small"
            },
            &format!("{} °C of 85", tidy(s.chip, 1)),
        );
        // What it costs.
        let lines = [
            format!(
                "Air {} m³/s ({} CFM), warming {} K",
                tidy(s.flow, 3),
                whole(cfm(s.flow)),
                tidy(s.outlet - f64::from(self.inlet), 1)
            ),
            format!(
                "Server {} W, fans {} W, total {} W",
                whole(s.it),
                tidy(s.fan, 1),
                whole(s.total)
            ),
        ];
        svg.text((8.0, 146.0), "lf-small", &lines[0]);
        svg.text((8.0, 166.0), "lf-small", &lines[1]);
        let kw = self.heat_kw();
        let need = match Self::min_speed(self.inlet, kw) {
            Some(m) => format!(
                "Slowest speed that holds 85 °C: {m}%, {} W of fans",
                tidy(Self::fan_w(m), 1)
            ),
            None => "No fan speed holds 85 °C here".to_owned(),
        };
        svg.text((8.0, 196.0), "lf-small", &need);
        let ratio = match Self::ratio(self.inlet, kw) {
            Some(r) => format!(
                "That is {} times what a {AIR_REF_INLET} °C inlet needs",
                tidy(r, 2)
            ),
            None => format!("No speed holds 85 °C at {AIR_REF_INLET} °C or here"),
        };
        svg.text((8.0, 216.0), "lf-small", &ratio);
        svg.text(
            (8.0, 240.0),
            if over {
                "lf-small lf-bad"
            } else {
                "lf-small lf-good"
            },
            if over {
                "The chip is over its limit"
            } else {
                "The chip is within its limit"
            },
        );
        svg.text(
            (8.0, 268.0),
            "lf-tiny lf-muted",
            "Model: flow ∝ speed, fan power ∝ speed³, leakage 0.4% a K above 60 °C.",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "inlet",
                "Inlet",
                (10.0, 45.0, 1.0),
                f64::from(self.inlet),
                format!("{} °C", self.inlet),
            ),
            slider(
                "heat",
                "Heat at 60 °C",
                (1.0, 8.0, 0.5),
                self.heat_kw(),
                format!("{} kW", tidy(self.heat_kw(), 1)),
            ),
            slider(
                "speed",
                "Fan speed",
                (20.0, 100.0, 1.0),
                f64::from(self.speed),
                format!("{}%", self.speed),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("inlet") {
            self.inlet = stop(v, 10, 45);
        }
        if let Some(v) = action.set("heat") {
            self.halves = stop(v * 2.0, 2, 16);
        }
        if let Some(v) = action.set("speed") {
            self.speed = stop(v, 20, 100);
        }
    }

    fn readout(&self) -> String {
        let s = self.now();
        format!(
            "With a {} °C inlet, {} kW of heat and the fans at {}%, the air leaves at {} °C, the hottest chip is at {} °C against its 85 °C limit, and the server and fans draw {} W, {} W of it fans.",
            self.inlet,
            tidy(self.heat_kw(), 1),
            self.speed,
            tidy(s.outlet, 1),
            tidy(s.chip, 1),
            whole(s.total),
            tidy(s.fan, 1),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let kw = self.heat_kw();
        all_wanted(goal, |key, want| match key {
            "heat" => is(want, kw),
            "inlet" => is(want, f64::from(self.inlet)),
            "doubled" => flag(want, Self::doubling_inlet(kw) == Some(self.inlet)),
            "held" => flag(want, Self::min_speed(self.inlet, kw) == Some(self.speed)),
            "lowest" => flag(
                want,
                Self::holds(self.inlet, kw, self.speed, AIR_LEAK)
                    && Self::best_speed(self.inlet, kw) == self.speed,
            ),
            _ => false,
        })
    }
}

// Six racks in a row: cool-aisle.

/// Each rack's air rise, K (lesson 2's DGX B300's 17 K, the model's here).
const RACK_RISE: f64 = 17.0;
/// Recirculated shares (the model's): open ends, open middles, contained.
const SHARE_END: f64 = 0.15;
const SHARE_MID: f64 = 0.08;
const SHARE_CONTAINED: f64 = 0.02;
/// Added share for each empty unit in a rack's front (the model's).
const SHARE_PER_U: f64 = 0.04;
/// A1's allowable top and the recommended top, °C (ASHRAE's, from its
/// reference card for the 5th edition).
const A1_TOP: f64 = 32.0;
const RECOMMENDED_TOP: f64 = 27.0;

/// A row of six racks with containment and one gap.
#[derive(Clone, Debug)]
pub struct Aisle {
    contained: bool,
    supply: u32,
    rack: usize,
    gap: u32,
}

impl Aisle {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            contained: spec.flag("contained"),
            supply: stop(spec.number("supply", 22.0), 18, 27),
            rack: usize::try_from(spec.whole("rack", 2).clamp(0, 5)).unwrap_or(2),
            gap: stop(spec.number("gap", 0.0), 0, 10),
        }
    }

    /// The inlet of a rack at an end or not, with `gap` empty units.
    fn inlet_of(contained: bool, supply: u32, end: bool, _rack: usize, gap: u32) -> f64 {
        let base = if contained {
            SHARE_CONTAINED
        } else if end {
            SHARE_END
        } else {
            SHARE_MID
        };
        let r = base + SHARE_PER_U * f64::from(gap);
        f64::from(supply) + r * RACK_RISE / (1.0 - r)
    }

    fn share(&self, i: usize) -> f64 {
        let base = if self.contained {
            SHARE_CONTAINED
        } else if i == 0 || i == 5 {
            SHARE_END
        } else {
            SHARE_MID
        };
        base + if i == self.rack {
            SHARE_PER_U * f64::from(self.gap)
        } else {
            0.0
        }
    }

    fn inlets(&self) -> [f64; 6] {
        std::array::from_fn(|i| {
            let r = self.share(i);
            f64::from(self.supply) + r * RACK_RISE / (1.0 - r)
        })
    }

    fn hottest(&self) -> (usize, f64) {
        self.inlets()
            .iter()
            .copied()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap_or((0, 0.0))
    }
}

impl Figure for Aisle {
    fn size(&self) -> (u32, u32) {
        (400, 270)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text((8.0, 16.0), "lf-small lf-bold", "Hot aisle (backs)");
        let inlets = self.inlets();
        if self.contained {
            svg.rect((4.0, 104.0, 392.0, 50.0), 4.0, "lf-soft");
            svg.text(
                (392.0, 150.0),
                "lf-tiny lf-end lf-muted",
                "contained cold aisle",
            );
        }
        for (i, t) in inlets.iter().enumerate() {
            let x = 8.0 + i as f64 * 65.0;
            let hot = *t > A1_TOP;
            let class = if hot {
                "lf-fill-bad"
            } else if *t > RECOMMENDED_TOP {
                "lf-fill-warn"
            } else {
                "lf-c3"
            };
            let look = if i == self.rack {
                format!("{class} lf-chosen")
            } else {
                class.to_owned()
            };
            svg.hit(&format!("rack:{i}"), &format!("Rack {}", i + 1), |s| {
                s.rect((x, 30.0, 58.0, 70.0), 4.0, &look);
                s.text(
                    (x + 29.0, 50.0),
                    "lf-mid lf-small lf-bold",
                    &format!("Rack {}", i + 1),
                );
                s.text((x + 29.0, 68.0), "lf-mid lf-small", "17 kW");
                if i == self.rack && self.gap > 0 {
                    s.text(
                        (x + 29.0, 88.0),
                        "lf-mid lf-small lf-bold",
                        &format!("gap {} U", self.gap),
                    );
                }
            });
            svg.text(
                (x + 29.0, 122.0),
                if hot {
                    "lf-mid lf-small lf-bad"
                } else {
                    "lf-mid lf-small"
                },
                &format!("{} °C", tidy(*t, 1)),
            );
            svg.text(
                (x + 29.0, 138.0),
                "lf-mid lf-tiny lf-muted",
                &format!("{}% back", tidy(self.share(i) * 100.0, 0)),
            );
        }
        svg.text(
            (8.0, 172.0),
            "lf-small lf-bold",
            &format!("Cold aisle (fronts), supply {} °C", self.supply),
        );
        let (h, t) = self.hottest();
        svg.text(
            (8.0, 198.0),
            "lf-small",
            &format!("Hottest inlet: rack {}, {} °C", h + 1, tidy(t, 1)),
        );
        let verdict = if t > A1_TOP {
            "Past A1's allowable 32 °C"
        } else if t > RECOMMENDED_TOP {
            "Past the recommended 27 °C, within A1's 32 °C"
        } else {
            "Within the recommended 18 to 27 °C"
        };
        svg.text(
            (8.0, 218.0),
            if t > A1_TOP {
                "lf-small lf-bad"
            } else {
                "lf-small"
            },
            verdict,
        );
        svg.text(
            (8.0, 246.0),
            "lf-tiny lf-muted",
            "Inlet = supply + r × 17 K / (1 − r); r is the share of exhaust coming back.",
        );
        svg.text(
            (8.0, 262.0),
            "lf-tiny lf-muted",
            "Shares, mixing and the 17 K rise are the model's.",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            toggle("contained", "Containment", self.contained),
            slider(
                "supply",
                "Supply air",
                (18.0, 27.0, 1.0),
                f64::from(self.supply),
                format!("{} °C", self.supply),
            ),
            slider(
                "gap",
                "Gap in the chosen rack",
                (0.0, 10.0, 1.0),
                f64::from(self.gap),
                format!("{} U", self.gap),
            ),
            pick(
                "rack",
                "Rack with the gap",
                &["1", "2", "3", "4", "5", "6"],
                self.rack,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if action.pressed() == Some("contained") {
            self.contained = !self.contained;
        }
        if let Some(v) = action.set("supply") {
            self.supply = stop(v, 18, 27);
        }
        if let Some(v) = action.set("gap") {
            self.gap = stop(v, 0, 10);
        }
        if let Some(i) = action.picked("rack") {
            self.rack = i.min(5);
        }
        if let Some(i) = action.hit("rack:").and_then(|s| s.parse::<usize>().ok())
            && i < 6
        {
            self.rack = i;
        }
    }

    fn readout(&self) -> String {
        let (h, t) = self.hottest();
        format!(
            "With containment {}, supply air at {} °C and a {} U gap in rack {}, the hottest inlet is rack {}'s at {} °C, {} A1's allowable 32 °C.",
            if self.contained { "on" } else { "off" },
            self.supply,
            self.gap,
            self.rack + 1,
            h + 1,
            tidy(t, 1),
            if t > A1_TOP { "past" } else { "within" },
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "gaps" => is(want, f64::from(u8::from(self.gap > 0))),
            "over" => flag(want, self.hottest().1 > A1_TOP),
            "contained" => flag(want, self.contained),
            _ => false,
        })
    }
}

// A cold-plate loop: cool-loop.

/// The model's heat network takes water at this temperature or more, °C.
const NETWORK_C: f64 = 50.0;
/// The model's design rise across the cold plates, K.
const DESIGN_RISE: f64 = 10.0;

/// A CDU's loop: flow, supply temperature, rack heat and liquid share.
#[derive(Clone, Debug)]
pub struct Loop {
    flow: u32,
    supply: u32,
    heat: u32,
    share: u32,
}

impl Loop {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            flow: stop(spec.number("flow", 120.0), 50, 400),
            supply: stop(spec.number("supply", 30.0), 20, 45),
            heat: stop(spec.number("heat", 120.0) / 5.0, 4, 30) * 5,
            share: stop(spec.number("share", 85.0) / 5.0, 10, 20) * 5,
        }
    }

    fn liquid_kw(&self) -> f64 {
        f64::from(self.heat) * f64::from(self.share) / 100.0
    }

    fn rise_at(&self, flow: u32) -> f64 {
        water_rise(self.liquid_kw(), f64::from(flow))
    }

    fn rise(&self) -> f64 {
        self.rise_at(self.flow)
    }

    fn ret(&self) -> f64 {
        f64::from(self.supply) + self.rise()
    }

    fn rise_ok(&self) -> bool {
        self.rise() <= DESIGN_RISE + 1e-9
    }

    fn usable(&self) -> bool {
        self.ret() >= NETWORK_C - 1e-9
    }
}

impl Figure for Loop {
    fn size(&self) -> (u32, u32) {
        (400, 280)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        // CDU on the left, rack on the right, supply above, return below.
        svg.rect((8.0, 40.0, 96.0, 110.0), 6.0, "lf-c1");
        svg.text((56.0, 84.0), "lf-mid lf-small lf-bold", "CDU");
        svg.text(
            (56.0, 102.0),
            "lf-mid lf-small",
            &format!("{} L/min", self.flow),
        );
        svg.rect((276.0, 40.0, 116.0, 110.0), 6.0, "lf-c2");
        svg.text((334.0, 66.0), "lf-mid lf-small lf-bold", "Rack");
        svg.text(
            (334.0, 84.0),
            "lf-mid lf-small",
            &format!("{} kW", self.heat),
        );
        svg.text(
            (334.0, 102.0),
            "lf-mid lf-small",
            &format!("{} kW liquid", tidy(self.liquid_kw(), 1)),
        );
        svg.text(
            (334.0, 120.0),
            "lf-mid lf-small",
            &format!(
                "{} kW air",
                tidy(f64::from(self.heat) - self.liquid_kw(), 1)
            ),
        );
        svg.arrow((104.0, 60.0), (276.0, 60.0), "lf-line");
        svg.text(
            (190.0, 52.0),
            "lf-mid lf-small",
            &format!("supply {} °C", self.supply),
        );
        svg.arrow((276.0, 130.0), (104.0, 130.0), "lf-line");
        svg.text(
            (190.0, 122.0),
            if self.rise_ok() {
                "lf-mid lf-small"
            } else {
                "lf-mid lf-small lf-bad"
            },
            &format!("return {} °C", tidy(self.ret(), 1)),
        );
        svg.text(
            (8.0, 178.0),
            if self.rise_ok() {
                "lf-small"
            } else {
                "lf-small lf-bad"
            },
            &format!("Rise {} K against the design's 10 K", tidy(self.rise(), 2)),
        );
        svg.text(
            (8.0, 200.0),
            if self.usable() {
                "lf-small lf-good"
            } else {
                "lf-small"
            },
            &if self.usable() {
                "Return warm enough for the 50 °C network".to_owned()
            } else {
                format!(
                    "Return {} K short of the 50 °C network",
                    tidy(NETWORK_C - self.ret(), 1)
                )
            },
        );
        svg.text(
            (8.0, 222.0),
            "lf-small",
            &format!(
                "Flow for a 10 K rise: {} L/min",
                tidy(water_lpm(self.liquid_kw(), DESIGN_RISE), 1)
            ),
        );
        svg.text(
            (8.0, 252.0),
            "lf-tiny lf-muted",
            "Return = supply + liquid heat / (flow × 4 180 J/(kg K)); 1 kg a litre.",
        );
        svg.text(
            (8.0, 268.0),
            "lf-tiny lf-muted",
            "The 10 K design rise, 45 °C top and 50 °C network are the model's.",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "flow",
                "Flow",
                (50.0, 400.0, 1.0),
                f64::from(self.flow),
                format!("{} L/min", self.flow),
            ),
            slider(
                "supply",
                "Supply",
                (20.0, 45.0, 1.0),
                f64::from(self.supply),
                format!("{} °C", self.supply),
            ),
            slider(
                "heat",
                "Rack heat",
                (20.0, 150.0, 5.0),
                f64::from(self.heat),
                format!("{} kW", self.heat),
            ),
            slider(
                "share",
                "Share to the liquid",
                (50.0, 100.0, 5.0),
                f64::from(self.share),
                format!("{}%", self.share),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("flow") {
            self.flow = stop(v, 50, 400);
        }
        if let Some(v) = action.set("supply") {
            self.supply = stop(v, 20, 45);
        }
        if let Some(v) = action.set("heat") {
            self.heat = stop(v / 5.0, 4, 30) * 5;
        }
        if let Some(v) = action.set("share") {
            self.share = stop(v / 5.0, 10, 20) * 5;
        }
    }

    fn readout(&self) -> String {
        format!(
            "With {} kW in the rack, {}% of it ({} kW) in the liquid, {} L/min and a supply at {} °C, the water rises {} K and returns at {} °C, {} for the model's 50 °C network, and {} kW goes to the room's air.",
            self.heat,
            self.share,
            tidy(self.liquid_kw(), 1),
            self.flow,
            self.supply,
            tidy(self.rise(), 2),
            tidy(self.ret(), 1),
            if self.usable() {
                "warm enough"
            } else {
                "too cold"
            },
            tidy(f64::from(self.heat) - self.liquid_kw(), 1),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "heat" => is(want, f64::from(self.heat)),
            "share" => is(want, f64::from(self.share)),
            "dt_ok" => flag(want, self.rise_ok()),
            "least" => flag(
                want,
                self.rise_ok()
                    && (self.flow == 50 || self.rise_at(self.flow - 1) > DESIGN_RISE + 1e-9),
            ),
            "ret_ok" => flag(want, self.usable()),
            _ => false,
        })
    }
}

// Rack power against the four ways: cool-density.

const TECHS: [&str; 4] = ["Air", "Rear door", "Cold plate", "Immersion"];
/// Air's limit, a rear door's and one immersion tank's, kW (the model's,
/// from Vertiv's and Asperitas' figures).
const AIR_KW: f64 = 20.0;
const DOOR_KW: f64 = 80.0;
const TANK_KW: f64 = 60.0;
/// The share of a cold-plate rack's heat in the liquid (lesson 2's model).
const PLATE_SHARE: f64 = 0.85;

/// A rack's power and the technology picked.
#[derive(Clone, Debug)]
pub struct Density {
    kw: u32,
    tech: usize,
}

impl Density {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            kw: stop(spec.number("kw", 17.0), 5, 150),
            tech: usize::try_from(spec.whole("tech", 0).clamp(0, 3)).unwrap_or(0),
        }
    }

    /// kW the liquid and the air carry with technology `tech`.
    fn split(tech: usize, kw: f64) -> (f64, f64) {
        match tech {
            0 => (0.0, kw),
            2 => (kw * PLATE_SHARE, kw * (1.0 - PLATE_SHARE)),
            // A rear door and a tank take it all to water.
            _ => (kw, 0.0),
        }
    }

    fn carries(tech: usize, kw: u32) -> bool {
        let k = f64::from(kw);
        match tech {
            0 => k <= AIR_KW + 1e-9,
            1 => k <= DOOR_KW + 1e-9,
            2 => k * (1.0 - PLATE_SHARE) <= AIR_KW + 1e-9,
            _ => k <= TANK_KW + 1e-9,
        }
    }

    fn first(kw: u32) -> Option<usize> {
        (0..4).find(|&t| Self::carries(t, kw))
    }

    /// The largest whole kW cold plates carry.
    fn plate_max() -> u32 {
        (5..=150).rev().find(|&k| Self::carries(2, k)).unwrap_or(5)
    }
}

impl Figure for Density {
    fn size(&self) -> (u32, u32) {
        (400, 270)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let px = |k: f64| 110.0 + k / 150.0 * 280.0;
        svg.text((8.0, 16.0), "lf-small lf-bold", "What each way carries, kW");
        for k in [0.0, 50.0, 100.0, 150.0] {
            svg.text((px(k), 30.0), "lf-tiny lf-mid lf-muted", &tidy(k, 0));
        }
        let top = |t: usize| match t {
            0 => AIR_KW,
            1 => DOOR_KW,
            2 => f64::from(Self::plate_max()),
            _ => TANK_KW,
        };
        for (t, name) in TECHS.iter().enumerate() {
            let y = 40.0 + t as f64 * 28.0;
            let ok = Self::carries(t, self.kw);
            svg.text(
                (8.0, y + 15.0),
                if t == self.tech {
                    "lf-small lf-bold"
                } else {
                    "lf-small"
                },
                name,
            );
            svg.rect(
                (px(0.0), y + 2.0, px(top(t)) - px(0.0), 18.0),
                3.0,
                if t == self.tech {
                    "lf-c4 lf-chosen"
                } else {
                    "lf-c4"
                },
            );
            svg.text(
                (px(top(t)) + 4.0, y + 15.0),
                if ok {
                    "lf-tiny lf-good"
                } else {
                    "lf-tiny lf-muted"
                },
                &format!("{} kW", tidy(top(t), 0)),
            );
        }
        let x = px(f64::from(self.kw));
        svg.line((x, 36.0), (x, 152.0), "lf-accent-line");
        svg.text(
            (x.min(330.0), 166.0),
            "lf-tiny lf-mid lf-accent",
            &format!("{} kW", self.kw),
        );
        let (liquid, air) = Self::split(self.tech, f64::from(self.kw));
        let ok = Self::carries(self.tech, self.kw);
        svg.text(
            (8.0, 190.0),
            if ok {
                "lf-small lf-good"
            } else {
                "lf-small lf-bad"
            },
            &format!(
                "{} {} {} kW",
                TECHS[self.tech],
                if ok { "carries" } else { "cannot carry" },
                self.kw
            ),
        );
        svg.text(
            (8.0, 210.0),
            "lf-small",
            &format!(
                "Air {} kW: {} m³/s at a 15 K rise",
                tidy(air, 1),
                tidy(air_m3s(air, 15.0), 2)
            ),
        );
        svg.text(
            (8.0, 230.0),
            "lf-small",
            &format!(
                "Water {} kW: {} L/min at a 10 K rise",
                tidy(liquid, 1),
                tidy(water_lpm(liquid, 10.0), 0)
            ),
        );
        svg.text(
            (8.0, 258.0),
            "lf-tiny lf-muted",
            "Limits are the model's, from Vertiv's and Asperitas' figures.",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "kw",
                "Rack power",
                (5.0, 150.0, 1.0),
                f64::from(self.kw),
                format!("{} kW", self.kw),
            ),
            pick("tech", "Cooling", &TECHS, self.tech),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("kw") {
            self.kw = stop(v, 5, 150);
        }
        if let Some(i) = action.picked("tech") {
            self.tech = i.min(3);
        }
    }

    fn readout(&self) -> String {
        let (liquid, air) = Self::split(self.tech, f64::from(self.kw));
        let first =
            Self::first(self.kw).map_or("none of the four".to_owned(), |t| TECHS[t].to_lowercase());
        let mut out = format!(
            "A {} kW rack with {} {}: {} kW to water and {} kW to air",
            self.kw,
            TECHS[self.tech].to_lowercase(),
            if Self::carries(self.tech, self.kw) {
                "is carried"
            } else {
                "is not carried"
            },
            tidy(liquid, 1),
            tidy(air, 1),
        );
        let _ = write!(out, "; the first way that carries it is {first}.");
        out
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "kw" => is(want, f64::from(self.kw)),
            "first" => flag(want, Self::first(self.kw) == Some(self.tech)),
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
        // The DGX B300's heat output.
        assert_eq!(whole(DGX_BTU_H * W_PER_BTU_H), "14\u{202f}500");
        // Air.
        assert_eq!(tidy(AIR_RHO * AIR_CP, 0), "1206");
        assert_eq!(tidy(air_m3s(17.0, 15.0), 2), "0.94");
        assert_eq!(whole(cfm(air_m3s(17.0, 15.0))), "1\u{202f}991");
        assert_eq!(tidy(air_m3s(14.5, 15.0), 3), "0.802");
        assert_eq!(whole(cfm(air_m3s(14.5, 15.0))), "1\u{202f}698");
        assert_eq!(tidy(0.3048_f64.powi(3) / 60.0, 7), "0.0004719");
        assert_eq!(tidy(air_m3s(14.5, 15.0) / 0.3048_f64.powi(3), 1), "28.3");
        // Fans.
        assert_eq!(tidy(1.2_f64.powi(3), 3), "1.728");
        assert_eq!(tidy(1.1_f64.powi(3), 2), "1.33");
        assert_eq!(tidy(1.2_f64.powi(2), 2), "1.44");
        // Water.
        assert_eq!(tidy(volumetric_ratio(), 0), "3466");
        assert_eq!(whole(995.65 * 4179.8 / (1.204 * 1006.0)), "3\u{202f}436");
        assert_eq!(tidy(WATER_CP / AIR_CP, 2), "4.16");
        assert_eq!(tidy(1000.0 / 1.2, 0), "833");
        assert_eq!(tidy(LAKE_LPS * WATER_CP * LAKE_RISE / 1e6, 1), "15.4");
        assert_eq!(tidy(14e6 / (LAKE_LPS * WATER_CP), 1), "7.3");
        assert_eq!(tidy(water_lpm(120.0, 10.0), 1), "172.2");
        assert_eq!(tidy(water_lpm(120.0, 10.0), 2), "172.25");
        assert_eq!(tidy(120_000.0 / (WATER_CP * 10.0), 2), "2.87");
        assert_eq!(tidy(air_m3s(120.0, 15.0), 2), "6.63");
        assert_eq!(whole(cfm(air_m3s(120.0, 15.0))), "14\u{202f}056");
        assert_eq!(tidy(water_lpm(120.0, 10.0) / 60.0, 2), "2.87");
        assert_eq!(tidy(water_lpm(102.0, 10.0), 0), "146");
        assert_eq!(tidy(120.0 * 0.85, 0), "102");
        // Immersion.
        assert_eq!(
            tidy(TANK_TYPICAL_KW * 1000.0 / (TANK_FLOW.0 * WATER_CP), 1),
            "15.3"
        );
        assert_eq!(
            tidy(TANK_TYPICAL_KW * 1000.0 / (TANK_FLOW.1 * WATER_CP), 1),
            "4.8"
        );
        // The laptops (Run 22).
        assert_eq!(97 - 36, 61);
        assert_eq!(64 - 51, 13);
    }

    #[test]
    fn the_classes_are_the_cards() {
        // ASHRAE's reference card for the 5th edition (2021, revised
        // 2024), Tables 2.1, 2.2 and 3.1: allowable inlet, °C.
        let air = [("A1", 15, 32), ("A2", 10, 35), ("A3", 5, 40), ("A4", 5, 45)];
        let (recommended, h1_recommended, h1_allowable) = ((18, 27), (18, 22), (15, 25));
        let water = [17, 27, 32, 40, 45];
        let text: String = cooling()
            .steps
            .iter()
            .filter_map(|s| match s {
                learn_types::Step::Text { body } => Some(body.clone()),
                learn_types::Step::Figure { caption, .. } => Some(caption.clone()),
                _ => None,
            })
            .collect();
        for (class, lo, hi) in air {
            assert!(
                text.contains(&format!("**{class}** {lo} to {hi} °C")),
                "{class}"
            );
        }
        assert!(text.contains(&format!(
            "range for all four, {} to {} °C",
            recommended.0, recommended.1
        )));
        assert!(text.contains(&format!(
            "a recommended {} to {} °C and an allowable {} to {} °C",
            h1_recommended.0, h1_recommended.1, h1_allowable.0, h1_allowable.1
        )));
        assert!(text.contains(&format!(
            "at {}, {}, {}, {} and {} °C, and **W+** above {} °C",
            water[0], water[1], water[2], water[3], water[4], water[4]
        )));
        // The figures' thresholds.
        assert!((A1_TOP - f64::from(air[0].2)).abs() < 1e-9);
        assert!((RECOMMENDED_TOP - f64::from(recommended.1)).abs() < 1e-9);
        let mut f = Loop::new(&fig("cool-loop"));
        f.act(&set("supply", 99.0));
        assert_eq!(f.supply, water[4]);
    }

    #[test]
    fn the_air_model_balances() {
        // At full speed and the reference, the numbers the text uses.
        let s = Air::state(25.0, 4000.0, 100);
        assert!((s.outlet - 25.0 - s.total / (AIR_RHO * AIR_CP * 0.4)).abs() < 1e-9);
        assert!((s.chip - s.outlet - AIR_SINK_K).abs() < 1e-9);
        assert_eq!(whole(cfm(AIR_V_MAX)), "848");
        // The chip and the draw agree with each other.
        for speed in [20, 44, 75, 100] {
            let s = Air::state(30.0, 6000.0, speed);
            let it = 6000.0 * (1.0 + AIR_LEAK * (s.chip - AIR_LEAK_REF));
            assert!((s.it - it).abs() < 1e-6);
        }
        let mut f = Air::new(&fig("cool-air"));
        assert!(f.draw().contains("Hottest chip"));
        assert!(f.readout().contains("25 °C inlet"));
        f.act(&set("heat", 8.0));
        f.act(&set("inlet", 45.0));
        f.act(&set("speed", 20.0));
        assert!(f.draw().contains("over its limit"));
        f.act(&set("heat", 0.2));
        assert_eq!(f.halves, 2);
    }

    #[test]
    fn fan_power_doubles_at_32() {
        assert_eq!(Air::min_speed(20, 4.0), Some(40));
        assert_eq!(tidy(Air::fan_w(40), 1), "25.6");
        assert_eq!(Air::min_speed(31, 4.0), Some(50));
        assert_eq!(tidy(Air::fan_w(50), 1), "50");
        assert_eq!(tidy(Air::fan_w(50) / Air::fan_w(40), 2), "1.95");
        assert_eq!(Air::min_speed(32, 4.0), Some(51));
        assert_eq!(tidy(Air::fan_w(51), 1), "53.1");
        assert_eq!(tidy(Air::fan_w(51) / Air::fan_w(40), 2), "2.07");
        assert_eq!(tidy(40.0 * 2_f64.cbrt(), 1), "50.4");
        assert_eq!(Air::min_speed(45, 4.0), Some(71));
        // No inlet asks 80% of 4 kW.
        assert!((10..=45).all(|t| Air::min_speed(t, 4.0).is_some_and(|s| s < 80)));
        // The model node at 35 °C.
        assert_eq!(Air::min_speed(35, 4.0), Some(54));
        let hot = Air::state(35.0, 4000.0, 54);
        assert_eq!(tidy(hot.outlet, 0), "52");
        // The doubling inlet for every heat.
        for halves in 2..=16 {
            let kw = f64::from(halves) / 2.0;
            let want = if halves == 2 || halves == 15 { 33 } else { 32 };
            assert_eq!(Air::doubling_inlet(kw), Some(want), "{kw} kW");
        }
        // The goal: only 32 °C at 51%.
        let goal = "heat=4&doubled=1&held=1";
        let mut hits = Vec::new();
        for inlet in 10..=45 {
            for speed in 20..=100 {
                let mut f = Air::new(&fig("cool-air"));
                f.act(&set("inlet", f64::from(inlet)));
                f.act(&set("speed", f64::from(speed)));
                if f.reached(goal) {
                    hits.push((inlet, speed));
                }
            }
        }
        assert_eq!(hits, vec![(32, 51)]);
    }

    #[test]
    fn the_cheapest_speed_is_not_the_slowest() {
        assert_eq!(Air::min_speed(25, 4.0), Some(44));
        assert_eq!(Air::best_speed(25, 4.0), 75);
        let best = Air::state(25.0, 4000.0, 75);
        let slow = Air::state(25.0, 4000.0, 44);
        let full = Air::state(25.0, 4000.0, 100);
        assert_eq!(whole(best.total), "4\u{202f}197");
        assert_eq!(whole(best.fan), "169");
        assert_eq!(tidy(best.chip, 1), "61.8");
        assert_eq!(whole(slow.total), "4\u{202f}425");
        assert_eq!(whole(slow.fan), "34");
        assert_eq!(tidy(slow.chip, 1), "84.4");
        assert_eq!(whole(slow.it - best.it), "362");
        assert_eq!(whole(best.fan - slow.fan), "135");
        assert_eq!(whole(full.total), "4\u{202f}303");
        // The best speed at every inlet with 4 kW, always faster than the
        // slowest that holds, and the chip there.
        for t in 10..=45 {
            let b = Air::best_speed(t, 4.0);
            assert!(b == 75 || b == 76, "{t}: {b}");
            assert!(Air::min_speed(t, 4.0).is_some_and(|m| m < b), "{t}");
        }
        assert_eq!(tidy(Air::state(10.0, 4000.0, 75).chip, 0), "46");
        assert_eq!(Air::best_speed(45, 4.0), 76);
        assert_eq!(tidy(Air::state(45.0, 4000.0, 76).chip, 0), "82");
        // The best speed is the leakage's: swept at 25 °C and 4 kW.
        let sweep = [
            (0.0, 42, 42),
            (0.001, 52, 43),
            (0.002, 63, 43),
            (0.003, 70, 44),
            (0.004, 75, 44),
            (0.006, 83, 45),
        ];
        for (leak, best, slowest) in sweep {
            assert_eq!(Air::best_speed_leaking(25, 4.0, leak), best, "{leak}");
            assert_eq!(
                Air::min_speed_leaking(25, 4.0, leak),
                Some(slowest),
                "{leak}"
            );
        }
        // With no leakage the slowest that holds is the cheapest everywhere.
        for t in 10..=45 {
            for halves in 2..=16 {
                let kw = f64::from(halves) / 2.0;
                let slow = Air::min_speed_leaking(t, kw, 0.0);
                if let Some(s) = slow {
                    assert_eq!(Air::best_speed_leaking(t, kw, 0.0), s, "{t} {kw}");
                }
            }
        }
        let goal = "heat=4&inlet=25&lowest=1";
        let mut f = Air::new(&fig("cool-air"));
        assert!(!f.reached(goal));
        let hits: Vec<u32> = (20..=100)
            .filter(|&s| {
                f.act(&set("speed", f64::from(s)));
                f.reached(goal)
            })
            .collect();
        assert_eq!(hits, vec![75]);
    }

    #[test]
    fn a_gap_pushes_a_rack_past_a1() {
        let f = Aisle::new(&fig("cool-aisle"));
        assert!(!f.reached("gaps=1&over=1"));
        assert_eq!(tidy(f.hottest().1, 1), "25");
        assert_eq!(tidy(Aisle::inlet_of(false, 22, true, 0, 6), 1), "32.9");
        assert_eq!(tidy(Aisle::inlet_of(false, 22, false, 2, 8), 1), "33.3");
        assert_eq!(tidy(Aisle::inlet_of(false, 22, true, 0, 5), 1), "31.2");
        assert_eq!(tidy(Aisle::inlet_of(false, 22, false, 2, 7), 1), "31.6");
        assert_eq!(tidy(Aisle::inlet_of(true, 22, false, 2, 9), 1), "32.4");
        assert!(Aisle::inlet_of(true, 22, false, 2, 8) <= A1_TOP);
        // The smallest gap past 32 °C for each supply, end and middle.
        let smallest = |contained: bool, supply: u32, end: bool| {
            (1..=10).find(|&u| Aisle::inlet_of(contained, supply, end, 0, u) > A1_TOP)
        };
        assert_eq!(smallest(false, 22, true), Some(6));
        assert_eq!(smallest(false, 22, false), Some(8));
        assert_eq!(smallest(true, 22, true), Some(9));
        assert_eq!(smallest(false, 27, true), Some(2));
        assert_eq!(smallest(true, 18, true), None);
        assert_eq!(smallest(true, 18, false), None);
        // A colder supply never needs a smaller gap.
        for c in [false, true] {
            for e in [false, true] {
                for s in 18..27 {
                    let a = smallest(c, s, e).unwrap_or(11);
                    let b = smallest(c, s + 1, e).unwrap_or(11);
                    assert!(a >= b);
                }
            }
        }
        // Containment never makes a gap worse at the same supply.
        for s in 18..=27 {
            for u in 0..=10 {
                assert!(
                    Aisle::inlet_of(true, s, false, 2, u) <= Aisle::inlet_of(false, s, false, 2, u)
                );
            }
        }
        // By the controls.
        let mut f = Aisle::new(&fig("cool-aisle"));
        f.act(&hit("rack:0"));
        f.act(&set("gap", 6.0));
        assert!(f.reached("gaps=1&over=1"));
        assert!(f.draw().contains("Past A1"));
        assert!(f.readout().contains("rack 1's at 32.9 °C"));
        f.act(&set("gap", 5.0));
        assert!(!f.reached("gaps=1&over=1"));
        f.act(&press("contained"));
        f.act(&choose("rack", 3));
        f.act(&set("gap", 9.0));
        assert!(f.reached("gaps=1&over=1&contained=1"));
        // No gap: never past A1, even at 27 °C open.
        let mut g = Aisle::new(&fig("cool-aisle"));
        g.act(&set("supply", 27.0));
        assert!(!g.reached("over=1"));
        assert!(g.draw().contains("Past the recommended"));
    }

    #[test]
    fn the_loop_flow_for_120_kw() {
        let goal = "heat=120&share=100&dt_ok=1&least=1";
        let mut f = Loop::new(&fig("cool-loop"));
        assert!(!f.reached(goal));
        assert_eq!(tidy(f.rise(), 1), "12.2");
        assert_eq!(tidy(f.ret(), 1), "42.2");
        f.act(&set("share", 100.0));
        let hits: Vec<u32> = (50..=400)
            .filter(|&q| {
                f.act(&set("flow", f64::from(q)));
                f.reached(goal)
            })
            .collect();
        assert_eq!(hits, vec![173]);
        assert_eq!(tidy(water_rise(120.0, 172.0), 2), "10.01");
        assert_eq!(tidy(water_rise(120.0, 173.0), 2), "9.96");
        assert_eq!(tidy(water_rise(120.0, 120.0), 1), "14.4");
        assert_eq!(tidy(water_rise(102.0, 147.0), 2), "9.96");
        assert!(f.draw().contains("Flow for a 10 K rise: 172.2 L/min"));
    }

    #[test]
    fn reuse_needs_a_supply_of_40() {
        let goal = "ret_ok=1&dt_ok=1";
        assert!(!Loop::new(&fig("cool-loop")).reached(goal));
        // Over the whole space, the lowest supply that reaches it.
        let mut example = None;
        for heat in 4..=30 {
            for share in 10..=20 {
                for flow in 50..=400 {
                    let f = Loop {
                        flow,
                        supply: 40,
                        heat: heat * 5,
                        share: share * 5,
                    };
                    if f.reached(goal) {
                        example = Some((heat * 5, share * 5, flow));
                    }
                    for supply in 20..40 {
                        let g = Loop {
                            supply,
                            ..f.clone()
                        };
                        assert!(!g.reached(goal));
                    }
                }
            }
        }
        assert!(example.is_some());
        let exact = Loop {
            flow: 150,
            supply: 40,
            heat: 110,
            share: 95,
        };
        assert!(exact.reached(goal));
        // The examples of the text.
        let mut f = Loop::new(&fig("cool-loop"));
        f.act(&set("supply", 41.0));
        f.act(&set("flow", 147.0));
        assert!(f.reached(goal));
        assert_eq!(tidy(f.ret(), 2), "50.96");
        f.act(&set("supply", 45.0));
        assert_eq!(tidy(f.ret(), 2), "54.96");
        assert!(f.readout().contains("warm enough"));
        f.act(&set("supply", 30.0));
        f.act(&set("flow", 50.0));
        assert_eq!(tidy(f.ret(), 0), "59");
        assert_eq!(tidy(f.rise(), 0), "29");
        assert!(f.reached("ret_ok=1"));
        assert!(!f.reached(goal));
        // The highest return within the design rise: 55 °C.
        let top = Loop {
            flow: 400,
            supply: 45,
            heat: 150,
            share: 100,
        };
        assert!(top.ret() < 70.0);
    }

    #[test]
    fn cold_plates_carry_the_nvl72() {
        assert_eq!(Density::plate_max(), 133);
        assert_eq!(tidy(134.0 * (1.0 - PLATE_SHARE), 2), "20.1");
        assert_eq!(tidy(120.0 * (1.0 - PLATE_SHARE), 0), "18");
        for kw in 5..=150 {
            let want = match kw {
                5..=20 => Some(0),
                21..=80 => Some(1),
                81..=133 => Some(2),
                _ => None,
            };
            assert_eq!(Density::first(kw), want, "{kw}");
        }
        let goal = "kw=120&first=1";
        let mut f = Density::new(&fig("cool-density"));
        assert!(!f.reached(goal));
        f.act(&set("kw", 120.0));
        assert!(!f.reached(goal));
        let hits: Vec<usize> = (0..4)
            .filter(|&t| {
                f.act(&choose("tech", t));
                f.reached(goal)
            })
            .collect();
        assert_eq!(hits, vec![2]);
        f.act(&choose("tech", 2));
        assert!(f.draw().contains("Cold plate carries 120 kW"));
        assert!(f.readout().contains("102 kW to water and 18 kW to air"));
        f.act(&choose("tech", 3));
        assert!(f.draw().contains("Immersion cannot carry 120 kW"));
    }

    #[test]
    fn every_figure_is_found() {
        for id in ["cool-air", "cool-aisle", "cool-loop", "cool-density"] {
            assert!(figure(&fig(id)).is_some());
        }
        assert!(figure(&fig("pwr-chain")).is_none());
    }
}
