//! Lesson 9: working safely in a hall.
//!
//! Its figures: an isolation played as steps on a model rack fed twice
//! through two UPSs; a rack in side view, by statics about its front
//! edge, with anti-tip feet, a loading order and one device out on its
//! rails; one person's day of noise, its L_EX,8h by the energy sum,
//! against Directive 2003/10/EC's action values and limit; and an
//! oxygen-reduced room under the bands of DGUV Information 205-006.
//!
//! Sources, read on 10 December 2026: Directive 2003/10/EC (noise),
//! 2014/35/EU (the Low Voltage Directive) and 90/269/EEC (manual
//! handling), in the copies retained on legislation.gov.uk, because
//! EUR-Lex answered this machine with an empty challenge page; the
//! Arbobesluit, articles 3.4, 3.5, 3.5g, 5.2, 5.3 and 6.6 to 6.11, from the
//! official BWB repository (BWBR0008498, the version in force from 1
//! August 2026), because wetten.overheid.nl asked for a browser; the
//! Arboportaal's "Wat zegt de wet over tillen en dragen" and its tips
//! page; NEN's training pages for VP, VOP and IV/WV under NEN 3140; an
//! ISSA Section Electricity flyer on the five safety rules (German); 29
//! CFR 1910.147 in Cornell's Legal Information Institute copy (OSHA's
//! own pages answered 403) and 29 CFR 1910.333 in the eCFR; NVIDIA's
//! MMS4X00-NM-T specification page (last updated 31 March 2026); NVIDIA's DGX B300 User Guide, "Safety" and
//! "Introduction" (both last updated 10 November 2026), and its service
//! manual; Lenovo's GB300 NVL72 documentation, "Installation
//! Guidelines", "Working inside the rack solution with the power on",
//! "Handling static-sensitive devices" and "Safety inspection
//! checklist"; Rittal's assembly instructions for the VX IT stabiliser
//! 5301.325; SUVA's page on laser classes (by SN EN 60825-1:2014);
//! DGUV Information 205-006 (June 2013, updated January 2019) and
//! 205-026 (October 2024, the text of VdS 3518, whose copyright forbids
//! reproduction, so it is given by its facts); NEN's page for
//! NEN-EN 15004-1:2025; Regulation (EU) 2024/573 (F-gases), consolidated
//! text of 20 February 2024 through the Commission's download; the UK's
//! Control of Noise at Work Regulations 2005, Schedule 1, and HSE's
//! noise ready-reckoner; Alnuaimy, Shushura and Zhyrov, "Impact of Noise
//! Inside Server Room", CEUR Workshop Proceedings vol. 3149 (2022);
//! NVIDIA's DGX SuperPOD H100 "Sound Mitigation" page; NIST SP 800-88
//! Rev. 2 (September 2025). 3M's press release of 20 December 2022 was
//! read only through a fetching tool, so it is given by its facts.
//!
//! Could not be read: OSHA's own site, BAuA's TROS, 3M's page on the
//! completion of its exit, Cisco's transceiver datasheet, Germany's BfS
//! laser page, Vertiv's CoolChip PDF (encrypted), the OCP leak paper
//! (its fonts did not decode), and NEN's page for EN 54-20. EN 50110-1,
//! NEN 3140, IEC 60825-1, ISO 1999 and EN 15004's own text were not read.
//!
//! Every mass, distance, pull, foot reach, noise level and isolation
//! rule inside a figure that is not named as a vendor's, a standard's
//! or a regulator's is the model's, and none of them is a safe limit.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![safety()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "hall-loto" => Box::new(Loto::new(spec)),
        "hall-tip" => Box::new(Tip::new(spec)),
        "hall-noise" => Box::new(Noise::new(spec)),
        "hall-gas" => Box::new(Gas::new(spec)),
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

/// `text` with its first letter made a capital.
fn capital(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

/// Quarter hours as read: "1 h 15 min", "45 min", "2 h".
fn hours(quarters: u32) -> String {
    let (h, m) = (quarters / 4, (quarters % 4) * 15);
    match (h, m) {
        (0, 0) => "0 h".to_owned(),
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

// Numbers of the text from the sources.

/// Standard gravity, m/s².
const G: f64 = 9.80665;
/// NVIDIA's DGX B300 with power supplies, kg (its "Introduction").
const DGX_KG: f64 = 168.0;
/// The NIOSH equation's most, kg, under ideal conditions (Arboportaal).
const NIOSH_KG: f64 = 23.0;
/// Directive 2003/10/EC, Article 3(1): action values and limit, dB(A).
const LOWER_DB: f64 = 80.0;
const UPPER_DB: f64 = 85.0;
const LIMIT_DB: f64 = 87.0;

/// People the arithmetic asks for to carry `kg` at `each` kg a person.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn people(kg: f64, each: f64) -> u32 {
    (kg / each).ceil().max(0.0) as u32
}

#[allow(clippy::too_many_lines)]
fn safety() -> Lesson {
    let dgx_moment = DGX_KG * G * DEVICE_AHEAD;
    let empty_hold = RACK_KG * G * RACK_BACK;
    let alone_off = Tip::heaviest(false, false);
    let alone_on = Tip::heaviest(true, false);
    let full_off = Tip::heaviest(false, true);
    let no_pull = empty_hold / (G * DEVICE_AHEAD);
    let (_, turn_at) = moments(false, alone_off, [false, false, false, true], Some(3));
    let (_, turn_past) = moments(false, alone_off + 1, [false, false, false, true], Some(3));
    let pull_top = PULL_N * BAY_M[3];
    let (hold_first, turn_first) = moments(true, 168, [false, false, false, true], Some(3));
    let safe_on = orders()
        .iter()
        .filter(|o| loads_safely(**o, 168, true))
        .count();
    let safe_off = orders()
        .iter()
        .filter(|o| loads_safely(**o, 168, false))
        .count();
    let day = exposure(8, 4, 0.0);
    let longest = Noise::longest(0);
    let even = 8.0 * (10_f64.powf(LOWER_DB / 10.0) - 10_f64.powf(OFFICE_DB / 10.0))
        / (10_f64.powf(HOT_DB / 10.0) - 10_f64.powf(OFFICE_DB / 10.0));
    Lesson::new("datacentre", "safety", "Working safely in a hall", 55)
    .summary("What a site induction covers and why: access, electrical work and isolation, lifting, rack tipping, lasers, heat and noise, fire suppression and oxygen-reduced rooms, liquids, static and returned drives. Awareness, not a qualification.")
    .text(r##"
Lesson 8 closed with "Next: the hall itself." Here it is, and this lesson is about the people in it.

**What this lesson is, and is not.** It is awareness: what a site induction will cover, and why. It is not a qualification. Nobody works on an electrical installation, lifts equipment or enters a hall on the strength of a lesson. The site's induction, its written procedures and the people it appoints decide who may do what, and where they differ from anything here, they win. Where a procedure is shown below, it is shown so that you recognise its shape, not so that you can carry it out.

**Getting in.** Until you are inducted you are escorted. Halls are entered with a badge, often through a mantrap (two doors of which only one opens at a time, so that one badge lets one person through), and every entry is logged. That description is general practice, not taken from a document read for this lesson. The vendors ask for it: NVIDIA's DGX B300 User Guide (its "Safety" page, last updated 10 November 2026) wants a location whose access "is through the use of a TOOL or lock and key, or other means of security, and is controlled by the authority responsible for the location", and Lenovo's guide for its GB300 NVL72 rack says the equipment "must be installed in a restricted access location". One reason is in the room with you: the management network of "Remote management: BMC, IPMI, Redfish" is plugged into every server here, and a person at a rack can reach what the firewalls keep away from the internet.
"##)
    .text(&format!(r##"
**What is live.** Lesson 3 followed the power: 230 V from a phase to neutral and 400 V between phases on the feeds, every rack fed twice (A and B), and in an Open Rack V3 a busbar at a nominal 51 or 54 V with "100A continuous" per connector. Two things hold energy after a switch is opened: a UPS's batteries, which carry the load when the mains is gone (that is their job), and the capacitors in every power supply. NVIDIA: "Hazardous voltage, current, and energy levels are present inside the power supply"; "The product might be equipped with multiple power cords. To remove all hazardous voltages, disconnect all power cords"; and its power button "DOES NOT completely turn off the system AC power".

**Rules for products and rules for work.** The Low Voltage Directive, 2014/35/EU, applies to "electrical equipment designed for use with a voltage rating of between 50 and {} V for alternating current and between 75 and {} V for direct current" (Article 1). It rules what is sold, not how anyone works; a 54 V busbar is even below its direct-current range. Work is ruled by employment law. In the Netherlands the Arbobesluit, article 3.5, says electrical work that can be dangerous is done by "deskundige, voldoend onderrichte en daartoe bevoegde werknemers" (skilled, sufficiently instructed and authorised employees), and that work on or near an installation is done only when it is "spanningsloos", dead, with narrow exceptions for low voltage: an urgent need shown, an explicit order, an installation suited to it and effective measures taken. How it is done is written in EN 50110-1 for Europe and, in the Netherlands, NEN 3140 for low voltage. Neither norm was read for this lesson; NEN's own training pages were, and they name the roles: the installatieverantwoordelijke (IV) and the werkverantwoordelijke (WV), with their tasks and powers by NEN 3140; the vakbekwaam persoon (VP), who works "onder de verantwoordelijkheid van een werkverantwoordelijke (WV), aan laagspanningsinstallaties"; and the voldoend onderricht persoon (VOP), for "werkzaamheden aan elektrische installaties met beperkte risico's", among whom NEN counts "IT'ers" with access to switch rooms. Which role you hold, if any, is your employer's appointment, and every other country implements EN 50110-1 in its own way.

**Arc flash, at overview level.** When a fault lets current jump through air between conductors, the arc gives off heat, light, pressure and molten metal in a fraction of a second, enough to burn whoever stands in front of an open board. This paragraph is general knowledge: no standard that rates arcs, or the clothing against them, was read for this lesson. It is why panels and distribution boards are opened only by appointed, qualified people, and why the busbar's low voltage is no comfort: its current is high (my reading, not a quoted rule).
"##,
        whole(1000.0),
        whole(1500.0),
    ))
    .choice(
        "rules",
        "You work at a Dutch site as an IT engineer with access to a switch room. What sets how you may work on its electrical installation?",
        &[
            "The Low Voltage Directive, 2014/35/EU, because the PDUs carry its CE marking",
            "The Arbobesluit's article 3.5, through your employer's appointment of people under NEN 3140",
            "The power supply's own label, since it states its voltage",
            "Nothing, as long as the voltage is inside the directive's range",
        ],
        1,
        "The employer's law: the Arbobesluit's article 3.5 asks for skilled, sufficiently instructed and authorised employees and a dead installation, and NEN 3140 says how, with roles such as VOP for IT people with access to switch rooms. Your role is an appointment by your employer, not something a lesson gives.\n\nThe tempting first option reads a product rule as a work rule: the Low Voltage Directive says what may be sold, with its CE marking, and nothing about who opens a board. The last one turns the directive's scope into a permission.",
    )
    .text(r##"
**Isolating, as a shape.** Once more: this is what an induction will show you, not a licence to do it. On a site only someone appointed for that installation isolates it, by a written procedure.

The sequence usually taught as lock-out/tag-out: **notify** the people affected; **shut down** the equipment in an orderly way; **isolate**, opening the right isolator for every source; **lock** each isolator open, each person with their own lock; **tag** it with who and why; **release stored energy**; **verify** that voltage is absent; **work**; **restore**: check that the work is finished, tools are out and everyone is clear; warn the people affected; each person takes off their own lock and tag; tell the people affected that the locks are off; then the appointed person switches back on. That wording is the general one, in the style of the American rule 29 CFR 1910.147 (read in Cornell's Legal Information Institute copy; OSHA's site refused this machine), whose paragraph (d) sets the order: preparation, an orderly shutdown, isolation, lockout or tagout devices, then stored energy "relieved, disconnected, restrained, and otherwise rendered safe", then verification of isolation. Its paragraph (e) covers the release: the work area inspected, "all employees have been safely positioned or removed", each device removed by the employee who applied it, and the affected employees told that the devices are off before the equipment is started. That rule is for machines: in the US, electrical work falls under subpart S, whose lockout rule is 1910.333(b)(2) (read in the eCFR). There a qualified person verifies with test equipment that the parts are de-energised, and before re-energising, in the order given, the area is checked for tools and earths left behind, the people exposed are warned to stay clear, the locks and tags come off, and everyone is seen to be clear.

Europe's norm words it as five safety rules. An ISSA flyer (the electricity section of the International Social Security Association, in German) gives them as: disconnect (Freischalten); secure against reconnection; verify that voltage is absent; earth and short-circuit; cover or fence off neighbouring live parts. Only then is work released, and restoring runs in reverse; once any of the measures is lifted, the parts count as live again. That these are EN 50110-1's rules (DIN VDE 0105-100 in Germany) comes from secondary sources: the norm itself was not read. The two lists stress different things: the five rules add earthing and short-circuiting and covering what stays live nearby; the general list names telling people, shutting down and releasing stored energy as steps of their own.

**Around the work.** Work in a hall is done in a change window agreed in advance, from a method statement that says what will be done, by whom, in which order, and how it is undone, and risky work often has a second person present. That is site practice, not a law read for this lesson; the Arbobesluit makes it a rule for one case, a room with a high-voltage installation whose parts are not protected against touch, which is entered only "in aanwezigheid van een tweede daartoe bevoegd persoon".
"##)
    .figure(
        fig("hall-loto"),
        "One rack fed twice, as in lesson 3: feed A from UPS 1 through breaker A, feed B from UPS 2 through breaker B. Press the steps in the order an appointed person would take them; the figure plays them on its model. The model's rules: people are told and the servers shut down before the first isolator opens; opening UPS 1's mains input leaves feed A live, because the UPS carries on from its batteries; Lock locks and Tag tags every isolator open at that moment; a check counts only if it comes after the last isolator was opened, locked or tagged, and passes only if both feeds are dead; every Work is judged at the moment it is pressed, and one unsafe Work fails the whole sequence, whatever follows; Clear area checks the work finished, tools out and everyone clear, and only a Notify after it, then Restore, counts as a restore in the right order; any Restore out of order fails the sequence, whatever follows, while a Restore with nothing open does nothing. The model's Restore takes the locks off and switches on in one step, so its second Notify stands for both the warning before the locks come off and the notice before switching on. Opening UPS 1's input fails the sequence too: it is an action on equipment outside the work, and it puts feed A on batteries. The model has no stored energy in the rack: the power supplies' capacitors, which the vendor's procedure covers, are left out. Nor has it the five rules' fourth and fifth, earthing and short-circuiting and covering what stays live nearby: in the model Work follows Verify directly, which the five rules allow only once those are done or not needed. A model of one rack for awareness, not a site's procedure.",
    )
    .goal(
        "isolate",
        "Build a sequence that starts work with the rack dead, the servers shut down and the people told before the first isolation, every open breaker locked and tagged and a passing check after the last lock and tag, and then restores in the right order.",
        fig("hall-loto"),
        "worked=1&safe=1&restored=1",
        "Notify, Shut down, Open A, Open B, Lock, Tag, Verify, Work, Clear area, Notify, Restore. Leave any one out and the figure says why: without the first Notify nobody was told; without Shut down the servers lost power running; without Open B the rack is live through feed B; without Lock or Tag an open breaker is not secured; without Verify nothing proved the rack dead; without Clear area or the second Notify the power came back before the area was checked or the people told. Order matters where the rules say it does: a check counts only after the locks and tags, as the five rules put verifying after securing against reconnection and 1910.147 puts verification after the devices are applied: what is proved is the secured state you will work in. A Work pressed too early fails the sequence even if a safe Work follows, and so does a Restore pressed out of order. UPS 1's input is not a step of this isolation at all: opening it changes nothing at the rack, puts feed A on batteries, and fails the sequence.",
    )
    .hint("Two breakers feed the rack; a check counts only after the last lock and tag; clear the area and tell people before switching back on.")
    .goal(
        "omission",
        "Now show the classic omission: a sequence that starts work with feed A isolated and the rack still live through feed B.",
        fig("hall-loto"),
        "worked=1&live=b",
        "Open A without Open B, then Work: locks, tags and a notice on feed A change nothing about feed B. If you put a check before Work, it found voltage on feed B, which is the whole point of the third rule. The model node's power supplies are N+N across the feeds (lesson 3), so a server keeps running on one feed: a rack that went quiet on one side has not gone dead. Opening UPS 1's input instead of breaker A leaves both feeds live, because its batteries carry feed A.",
    )
    .hint("Isolate one feed only, then press Work.")
    .text(r##"
**Hot-swap: only what the vendor allows.** Some parts are made to be changed with the system running. Lenovo's guide for its GB300 NVL72: "You do not have to turn off the rack solution to remove or install hot-swap power supplies, hot-swap fans, or hot-plug USB devices", minding the redundancy rules for those parts. NVIDIA's DGX B300 guide: "When replacing a hot-plug power supply, unplug the power cord to the power supply being replaced before removing it from the server." What the guide does not name as hot-swap is changed with the system off and its cords out. Before working inside a running rack, Lenovo asks for no loose sleeves, no tie, scarf or badge rope that can dangle in, no jewellery, and nothing in a shirt pocket that can fall. Whether you work inside a running rack at all is the site's decision and appointment, not the vendor guide's.

**Static.** It harms parts more than people. NVIDIA recommends an ESD workstation, or else "an antistatic wrist strap attached to chassis ground (any unpainted metal surface)". Lenovo: keep a part in its static-protective package until it goes in, touch the package to unpainted metal on the outside of the rack for at least two seconds first, and take more care in cold weather, when heating dries the air.

**Liquid.** A rack cooled by liquid (lesson 4) brings coolant into the rack through quick disconnects, couplings meant to be parted and joined by hand. Lenovo's guide lists among the tools for its liquid-cooled rack "Quick connect caps", a "Spill kit", protective glasses and gloves, and a short list of approved coolants. Coolant near power is an electrical hazard as well as a spill, so a leak is the site's procedure, not a mop and your judgement (my reading).

**Parts that leave.** A failed part goes back to the vendor under a return authorisation, an RMA; NVIDIA's service manual describes it for the DGX B300's customer-replaceable units. A drive leaves only wiped or destroyed, as the site's policy says. NIST SP 800-88 Rev. 2 (September 2025) names three levels: Clear, by logical techniques against "simple, non-invasive data recovery techniques"; Purge, which makes recovery "infeasible using state-of-the-art laboratory techniques but preserves the ISM in a potentially reusable state"; and Destroy, which "results in the subsequent inability to use the ISM" (ISM is NIST's name for the storage medium). The Dutch NCSC's guidance on the same was not read.
"##)
    .text(&format!(r##"
**Lifting.** NVIDIA's "Introduction" page gives the DGX B300's weight as {} kg with its power supplies ("370.38 lbs"), 123 kg for the busbar version, and 207.6 kg packed. Its "Safety" page: "Conform to local occupational health and safety requirements when moving and lifting equipment. Use mechanical assistance or other suitable assistance when moving and lifting equipment." Lenovo lists a lift tool among the tools for its rack. Rails are rated too: NVIDIA's "rail racks are designed to carry only the weight of the server system. Do not use rail- mounted equipment as a workspace."

The law is the employer's again. Directive 90/269/EEC on the manual handling of loads asks the employer to use "mechanical equipment, in order to avoid the need for the manual handling" of loads, and lists in its Annex I what makes the handling risky: of the load (too heavy or too large, held away from the trunk) and of the working environment (an uneven floor among them), with no number of kilograms. The Dutch government's Arboportaal says the Arbo law sets no specific limit on how much a worker may lift or carry. It points to the NIOSH lifting equation, which it calls not compulsory but used by the Dutch Labour Authority (NLA), and which gives at most {} kg under ideal conditions, less when they are not ideal. Its tips page adds: with no aid at hand, lift heavy loads together with a colleague. That {} kg is the equation's value for one person under ideal conditions. It is not your safe limit, and the equation does not say it can be shared out over a team (my reading). Again, awareness: on a site, a lift is planned by the site, with its lift.
"##,
        tidy(DGX_KG, 0),
        tidy(NIOSH_KG, 0),
        tidy(NIOSH_KG, 0),
    ))
    .number(
        "people",
        "Divide the DGX B300's 168 kg by the 23 kg the NIOSH equation gives one person under ideal conditions, rounding up. How many people does the arithmetic ask for?",
        f64::from(people(DGX_KG, NIOSH_KG)),
        "people",
        &format!(
            "{}: {} kg / {} kg = {}, so {}. The number is the argument for a lift, not for a team: that many people cannot all hold one chassis close to their bodies (my reading), the {} kg is one person's value under ideal conditions rather than a share, and NVIDIA's guide asks for mechanical assistance.\n\nThe tempting {} rounds down, and leaves {} kg each, above the equation's value.",
            people(DGX_KG, NIOSH_KG),
            tidy(DGX_KG, 0),
            tidy(NIOSH_KG, 0),
            tidy(DGX_KG / NIOSH_KG, 1),
            people(DGX_KG, NIOSH_KG),
            tidy(NIOSH_KG, 0),
            people(DGX_KG, NIOSH_KG) - 1,
            tidy(DGX_KG / f64::from(people(DGX_KG, NIOSH_KG) - 1), 0),
        ),
    )
    .hint("168 / 23, then up to the next whole person.")
    .text(r##"
**Tipping.** NVIDIA's rack warnings, which it says are "required by UL": "The equipment rack must be anchored to an unmovable support to prevent it from tipping when a server or piece of equipment is extended from it." "Install equipment in the rack from the bottom up with the heaviest equipment at the bottom of the rack." "Extend only one piece of equipment from the rack at a time." Rittal's assembly instructions for the stabiliser of its VX IT rack (5301.325) warn of the "Risk of tipping due to displacement of centre of gravity", and say the stabiliser "is no substitute for floor mounting".

The statics: a rack tips over its front bottom edge when the moments turning it forwards about that edge exceed those holding it back. A mass m whose centre of mass lies a distance d behind the edge holds the rack back with m × g × d; one ahead of the edge, an extended server, turns it forwards with m × g × d; a horizontal pull F at height h turns it with F × h. Anti-tip feet move the edge forwards, which lengthens every arm behind it and shortens the arm of the extended server.
"##)
    .about(
        "moment",
        "A 168 kg server is out on its rails, its centre of mass 0.45 m ahead of the rack's front edge. What moment does its weight make about that edge, in newton metres, with g = 9.80665 m/s²?",
        dgx_moment,
        1.0,
        "N m",
        &format!(
            "About {} N m: 168 × 9.80665 × 0.45. An empty 138 kg rack (lesson 5's Rittal VX IT) with its centre of mass 0.5 m behind the edge holds back with 138 × 9.80665 × 0.5 = {} N m, less: by this statics the empty rack goes over with the server's weight alone, before anyone pulls. The distances are the next figure's model.\n\nThe tempting {} forgets g, and gives kilogram metres, not newton metres.",
            tidy(dgx_moment, 1),
            tidy(empty_hold, 0),
            tidy(DGX_KG * DEVICE_AHEAD, 1),
        ),
    )
    .hint("Moment = mass × g × arm.")
    .figure(
        fig("hall-tip"),
        "A rack in side view, by the figure's model: statics only, moments about the front bottom edge. The model's: an empty rack of 138 kg (lesson 5's Rittal VX IT) with its centre of mass 0.5 m behind the edge; four bays with centres at 0.3, 0.8, 1.3 and 1.8 m; devices whose centre of mass is 0.45 m behind the edge when in and 0.45 m ahead of it when out; 40 kg in bays 1 to 3 (about lesson 5's model node) and the top bay's as you set it; anti-tip feet that move the edge 0.1 m forwards; and a pull of 200 N at the height of the device that is out, someone handling it. Press an empty bay to slide a device in (it passes through the extended position); press a loaded bay to pull it out or push it back. Real stability depends on the floor and the rack's fixing, castors and levelling feet, dynamic loads such as a jolt or a person leaning, and the rack maker's rating, none of which the model has. Its numbers are not safe limits. Do not use this statics to judge a real rack: the rack maker's rating, the vendor's instructions (NVIDIA's: the rack anchored before anything is extended) and the site's procedure decide.",
    )
    .goal(
        "heaviest",
        "With only the top device in the rack, the feet off and that device out, set the heaviest mass, in whole kilograms, at which the model's rack still stands.",
        fig("hall-tip"),
        &format!("alone=1&out=4&feet=0&top={alone_off}"),
        &format!(
            "{alone_off} kg. Holding: 138 × 9.80665 × 0.5 = {} N m. Turning: {alone_off} × 9.80665 × 0.45 + 200 × 1.8 = {} + {} = {} N m, just under; at {} kg it is {} N m and the rack goes over. Without the model's 200 N pull it would hold {} kg: the person at the device is half the story. With the feet on the same rack holds {alone_on} kg; with bays 1 to 3 loaded and the feet off, {full_off} kg. Every one of these numbers belongs to this model; a real rack's maker states its own, under its own conditions.\n\nThe tempting {} kg leaves out the pull, the force of the hands that drew the device out.",
            tidy(empty_hold, 0),
            tidy(f64::from(alone_off) * G * DEVICE_AHEAD, 0),
            tidy(pull_top, 0),
            tidy(turn_at, 0),
            alone_off + 1,
            tidy(turn_past, 0),
            tidy(no_pull.floor(), 0),
            tidy(no_pull.floor(), 0),
        ),
    )
    .hint("Empty the rack, put a device in the top bay only, switch the feet off, pull it out, then lower its mass until it stands.")
    .goal(
        "order",
        "With the feet on and a 168 kg device for the top bay, start from the empty rack and load all four bays without the rack tipping.",
        fig("hall-tip").set("top", 168).set("empty", 1),
        "top=168&feetall=1&loadedin=4&tipped=0",
        &format!(
            "Any order that does not put the top device in first: {safe_on} of the 24. Into an empty rack, 168 kg sliding in at the top turns it by 168 × 9.80665 × 0.35 + 200 × 1.8 = {} N m against 138 × 9.80665 × 0.6 = {} N m, even with the feet on: it goes over. One 40 kg device below is enough, in this model. With the feet off only the {safe_off} orders that load the top bay last stand. NVIDIA's warning goes further: heaviest at the bottom, so 168 kg would not be in the top bay at all.\n\nThe tempting answer, any order because the feet are on, is the one this goal is built against.",
            tidy(turn_first, 0),
            tidy(hold_first, 0),
        ),
    )
    .hint("Press Empty, then load the bottom bays before the top one.")
    .text(r##"
**Light you cannot see.** Lasers are classed by IEC 60825-1. SUVA, the Swiss accident insurer, summarises the classes of its Swiss edition (SN EN 60825-1:2014): Class 1 is safe under reasonably foreseeable conditions of operation; 1M is dangerous when viewed through optics such as lenses; for Class 2, looking into the beam for longer than 0.25 s can damage the retina; 2M, 3R, 3B and 4 follow, the last three increasingly dangerous. It adds that a Class 1 device often holds an inaccessible Class 3B or 4 laser inside, and that a laser whose class is unknown is treated as Class 4. A transceiver's own documents state its class: NVIDIA's specification page for one 800G single-mode module, the MMS4X00-NM-T (last updated 31 March 2026), says "The transceiver is a Class 1 laser product". The class is the closed product's, working as designed; a bare fibre end, an MPO trunk with its many fibres, or a magnifier between you and the end are other situations. Never look into a fibre or a connector end. Check light with an optical power meter, and an end face with an inspection scope.

**Heat.** Lesson 4 put the air leaving a server at its inlet plus its rise; lesson 2's DGX B300 rises 17 K, so a cold aisle at the recommended top of 27 °C gives a hot aisle near 44 °C, and one at A1's allowable 32 °C, near 49 °C. Time in a hot aisle is short and planned, with water and breaks, and how short is the site's rule: no regulator's heat limit was read for this lesson, so it gives none.
"##)
    .text(&format!(r##"
**Noise.** Directive 2003/10/EC (read in the copy retained on legislation.gov.uk, since EUR-Lex refused this machine) measures a worker's day as L_EX,8h, the "time-weighted average of the noise exposure levels for a nominal eight-hour working day" as ISO 1999 defines it, covering "all noises present at work". Its Article 3 sets a lower exposure action value of {} dB(A), an upper exposure action value of {} dB(A) and an exposure limit value of {} dB(A), with peak values beside them. At or above the lower value, workers are informed and trained, and above it hearing protectors are made available; at or above the upper value, "individual hearing protectors shall be used", and above it a programme of measures and signs follow; the limit is never to be exceeded. One sentence matters for the figure below: for the limit, exposure "shall take account of the attenuation provided by the individual hearing protectors worn by the worker"; "The exposure action values shall not take account of the effect of any such protectors." The Netherlands has the same three values in the Arbobesluit, articles 6.6 to 6.11.

A day of several periods adds up as energy:

    L_EX,8h = 10 × log10( Σ t_i / 8 × 10^(L_i / 10) )

with t_i in hours and L_i in dB(A). The directive prints no formula and ISO 1999 was not read; the UK's Control of Noise at Work Regulations 2005 (Schedule 1, read on legislation.gov.uk) find the same quantity from each period's duration and level against a reference of {} seconds, eight hours, but their formula is an image that did not come through as text. HSE's ready-reckoner agrees with the sum above: its example, 93 dB for one hour, is 80 points where 100 points is 85 dB(A) for eight hours, and the sum gives {}, which the table's rounding makes 80 (my computation).

How loud is a hall? No regulator's survey or peer-reviewed study of a GPU hall was found. One small study (Alnuaimy, Shushura and Zhyrov, CEUR Workshop Proceedings vol. 3149, 2022) measured a room with two racks: 82.7 dBA at its loudest point, 80 dBA between the racks, 69.4 dBA in the hallway. NVIDIA's DGX SuperPOD guide gives a DGX H100's sound power as 98.7 dB at 80% fan speed and up to 106 dB, a power at the source, not what reaches anyone's ear. The figure's levels are its own.
"##,
        tidy(LOWER_DB, 0),
        tidy(UPPER_DB, 0),
        tidy(LIMIT_DB, 0),
        whole(28_800.0),
        tidy(100.0 / 8.0 * 10_f64.powf((93.0 - UPPER_DB) / 10.0), 0),
    ))
    .about(
        "dose",
        "A day of 2 hours in the hot aisle at 88 dB(A), 1 hour in the cold aisle at 80 dB(A) and 5 hours in the office at 60 dB(A), the next figure's levels. What is its L_EX,8h, in dB(A), to a tenth?",
        (day * 10.0).round() / 10.0,
        0.1,
        "dB(A)",
        &format!(
            "{} dB(A): 10 × log10(2/8 × 10^8.8 + 1/8 × 10^8 + 5/8 × 10^6). The two hours in the hot aisle carry {}% of the energy. The day is above the lower action value: protectors made available, information and training.\n\nThe tempting {} averages the decibels by the hours, as if a logarithm were a quantity that adds.",
            tidy(day, 1),
            tidy(
                100.0 * 0.25 * 10_f64.powf(8.8) / (0.25 * 10_f64.powf(8.8) + 0.125 * 1e8 + 0.625 * 1e6),
                0
            ),
            tidy((2.0 * 88.0 + 80.0 + 5.0 * 60.0) / 8.0, 1),
        ),
    )
    .hint("Each period's share of 8 hours times 10^(L/10), summed, then 10 × log10.")
    .figure(
        fig("hall-noise"),
        "One person's day, by the figure's model: the hot aisle at 88 dB(A), the cold aisle at 80 dB(A) and the office at 60 dB(A), levels the model chose, not measurements; the office fills the rest of eight hours, and a longer day counts as it is. Set the hours in each aisle and the attenuation of the protectors worn in the aisles, a stated number taken as given: how a protector's rating becomes what a wearer gets is set by standards this lesson did not read. The figure works L_EX,8h by the energy sum and compares it as the directive says: the action values 80 and 85 dB(A) with the exposure without protectors, the limit 87 dB(A) with the exposure with them.",
    )
    .goal(
        "stay",
        "With no time in the cold aisle, set the longest stay in the hot aisle, in quarter hours, that keeps the day below the lower action value of 80 dB(A).",
        fig("hall-noise"),
        "cold=0&longest=1",
        &format!(
            "{}: 10 × log10(1.25/8 × 10^8.8 + 6.75/8 × 10^6) = {} dB(A); at {} it is {}. The exact break-even is {} hours: 88 dB(A) is 8 dB above 80, {} times the energy, so an hour and a quarter of it is a whole day's worth at 80. Protectors change nothing here, at any attenuation: the action values ignore them, by Article 3(2).\n\nThe tempting all-day answer applies the protectors' attenuation to the action value, which the directive forbids.",
            hours(longest),
            tidy(exposure(longest, 0, 0.0), 2),
            hours(longest + 1),
            tidy(exposure(longest + 1, 0, 0.0), 2),
            tidy(even, 2),
            tidy(10_f64.powf(0.8), 1),
        ),
    )
    .hint("Set the cold aisle to 0, then raise the hot aisle a quarter hour at a time.")
    .text(&format!(r##"
**Fire.** A hall's detection is often aspirating smoke detection: pipes draw air from the room to a sensitive detector, which can raise an alert before a fire is visible (a description from general knowledge; NEN's page for the detectors' standard refused this machine). Suppression is often a gas. DGUV Information 205-026 lists carbon dioxide, the inert gases IG-100, IG-01, IG-55 and IG-541, and the chemical agents HFC-227ea and FK-5-1-12. NEN's page for NEN-EN 15004-1:2025 gives its scope: the "design, installation, testing, maintenance and safety of gas extinguishing systems", total flooding with "electrically non-conducting gaseous fire extinguishants that do not leave a residue after discharge"; "CO2 is not included as it is covered by its own European standard". How long a gas must hold its concentration in the room, the hold time, is set in that standard, which was not read: this lesson gives no number for it.

The agents are changing. The F-gas Regulation, (EU) 2024/573, lists HFC-227ea in its Annex I with a global warming potential of {}, and from 1 January 2025 prohibits placing on the market fire protection equipment that contains or relies on Annex I gases, "except when required to meet safety requirements at the site of operation" (new equipment placed on the market; systems already installed are not banned by that point). Perfluoro(2-methyl-3-pentanone) is in its Annex III, with a potential of 0.114. That this ketone is FK-5-1-12, which 3M sold as Novec 1230, is from memory. 3M announced on 20 December 2022 that it would stop making all PFAS, fluorinated fluids among them, by the end of 2025 (read through a fetching tool, so not quoted; it did not name Novec), and its page on the exit's completion refused this machine. Whether a site's agent can still be refilled is a question for the site and its supplier.

**At an alarm.** DGUV Information 205-026 (October 2024, the text of VdS 3518) is German guidance for people in rooms with gas extinguishing systems. Its copyright forbids reproducing it, so here are its facts in my words. The alarm is at least 10 dB(A) louder than the room. Where people walk in, a delay must let anyone leave from any point without hurrying before the gas comes: at least 10 seconds, and 30 seconds has proved itself for room protection. At the alarm you stop, firefighting by hand included, and leave; you go back in only when someone the employer appointed releases the room after it has been measured and aired. A system is blocked, by an authorised person, when work would keep people from leaving in time and whenever people not instructed on it are inside, and fire protection is kept up some other way meanwhile; its stop button is for rescue only. Its annex counts oxygen below 12% by volume as dangerous to people.
"##,
        whole(3220.0),
    ))
    .text(r##"
**Oxygen-reduced rooms.** Some halls prevent fire rather than fight it: the air is kept low in oxygen so that things burn badly. People can go in, under rules. The guidance read for this lesson is Germany's DGUV Information 205-006, "Arbeiten in sauerstoffreduzierter Atmosphäre" (June 2013, updated January 2019). In the Netherlands the Arbobesluit itself, article 3.5g, third paragraph, counts any atmosphere with less than 18% oxygen by volume as a danger of asphyxiation ("gevaar voor verstikking"). There a worker may be present only once effective measures ("doeltreffende maatregelen") let them be there without danger. Where that cannot be done and entry is necessary, they are permanently observed, protected, and helped at once in direct danger (fourth paragraph). In the Netherlands every oxygen-reduced room below 18% falls under article 3.5g, whatever its German class, so the part of German class 0 below 18%, down to 17.0%, is no ordinary entry there. Dutch guidance specific to oxygen-reduced rooms was not found, and the German bands below are German. A design standard for such systems, NEN-EN 16750:2017+A1:2020, exists and was not read. The German document's facts, in my words, sort the room by its oxygen share by volume. Below 20.9% and down to 17.0%: class 0, entry for instructed persons. Below 17.0 and down to 15.0: class 1, which also needs a medical examination (the document's G 28) and, after 4 hours, a 30-minute break outside. Below 15.0 and down to 13.0: class 2, the same examination and a break of at least 30 minutes after 2 hours. Below 13.0: class 3, outside the document, with no entry unless specific further measures are taken, as a rule breathing apparatus independent of the room's air (the document points to DGUV Grundsatz G 26, on breathing apparatus). The values hold up to 700 m altitude. Oxygen that falls too low must raise an alarm that can be recognised from every point in the room; the document calls the lower alarm value the evacuation alarm. Who may enter is set in writing, nobody's workplace is in such a room for good, the oxygen is measured at least every 10 minutes and the record kept a year, and the door says "Bei Alarm betreten verboten!", no entry on an alarm. On an alarm, a person inside leaves the room at once. Anyone who feels unwell leaves too, and sees a doctor if it does not pass within 30 minutes.
"##)
    .figure(
        fig("hall-gas"),
        "An oxygen-reduced room under DGUV Information 205-006's table, as summarised above; the figure adds no band of its own. Set the room's oxygen, the hours a person has been inside, whether they have had the examination the document asks for in classes 1 and 2, and whether the alarm sounds. The verdict is the document's: its class, its conditions and breaks, and its rule for an alarm. One rule is the figure's model: it sounds its low-oxygen evacuation alarm below 13.0%, where the document's table ends, so that a person inside always reads leave there; a real room's evacuation alarm is set by its operator from the room's design level and may lie well above 13%; never read 13% as the level at which rooms alarm. The dashed line at 18% is the Dutch Arbobesluit's article 3.5g: below it, a danger of asphyxiation, where a worker may be present only once effective measures let them be there without danger, or, where entry is necessary and that cannot be done, under permanent observation; below it the figure says so, and calls the German conditions German. The values hold up to 700 m; a site's own rules decide.",
    )
    .goal(
        "leave",
        "Bring the room to the state in which the document tells a person inside to leave at once, at an oxygen level and with a person for whom being inside would otherwise be allowed.",
        fig("hall-gas"),
        "leave=1&allowed=1",
        "The alarm, with the room in a class the person may be in: class 0 for anyone instructed, or class 1 or 2 with the examination and within its hours. An alarm means leave now, whatever the class.\n\nThe tempting answer, the lowest oxygen, is the document's entry rule: below 13.0% nobody enters without further measures, as a rule breathing apparatus independent of the room's air. In a real room, oxygen that falls below its set level triggers the evacuation alarm, which the document requires; the figure sounds its own below 13.0%, and keeps it apart from the alarm switch only to show which rule says 'leave now' in air a person may otherwise be in. Anyone who finds themselves in air thinner than the room's posted level leaves. A break that is due sends a person out for 30 minutes; that is a schedule, not an emergency.",
    )
    .hint("Make the person's stay allowed first (the examination, or more oxygen), then sound the alarm.")
    .text(
        "**What you can do now**

- Say what a site induction covers and why, and that this lesson qualifies you for none of it.
- Tell the rules for products (the Low Voltage Directive) from the rules for work (the Arbobesluit, EN 50110-1, NEN 3140), and name NEN 3140's roles.
- Put the steps of an isolation in the order an appointed person takes them, set the general lock-out/tag-out list beside the five safety rules, and find the feed or stored energy that keeps a rack live.
- Work moments about a rack's front edge, and say why feet, loading order and one device out at a time matter, and what the statics leave out.
- Turn hours and levels into L_EX,8h, and say which of 80, 85 and 87 dB(A) hearing protectors count for.
- Say what an alarm means in a room with gas suppression or reduced oxygen, and what the F-gas rules and 3M's exit change about the agents.
- Say how lasers are classed and why you never look into a fibre, and how a drive leaves the site.

Next: the lab, on your own machines.",
    )
}

// An isolation: hall-loto.

/// The steps a sequence is built from.
const STEPS: [&str; 11] = [
    "Notify",
    "Shut down",
    "UPS input",
    "Open A",
    "Open B",
    "Lock",
    "Tag",
    "Verify",
    "Work",
    "Clear area",
    "Restore",
];
const NOTIFY: usize = 0;
const SHUT: usize = 1;
const LOCK: usize = 5;
const TAG: usize = 6;
const VERIFY: usize = 7;
const WORK: usize = 8;
const CLEAR: usize = 9;
const RESTORE: usize = 10;
/// The longest sequence the figure takes.
const LONGEST: usize = 14;
/// The most reasons the drawing lists.
const REASONS: usize = 6;

/// How things stood when work started.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Judged {
    a_live: bool,
    b_live: bool,
    verified: bool,
    secured: bool,
    notified: bool,
    shut: bool,
    /// Whether any isolator had been opened.
    isolated: bool,
}

impl Judged {
    fn safe(self) -> bool {
        !self.a_live && !self.b_live && self.verified && self.secured && self.notified && self.shut
    }

    fn live(self) -> &'static str {
        match (self.a_live, self.b_live) {
            (false, false) => "none",
            (true, false) => "a",
            (false, true) => "b",
            (true, true) => "ab",
        }
    }
}

/// A sequence played on the model.
#[derive(Clone, Debug, Default)]
struct Run {
    /// Open: UPS 1's mains input, breaker A, breaker B.
    open: [bool; 3],
    locked: [bool; 3],
    tagged: [bool; 3],
    notified: bool,
    shut: bool,
    /// Whether people had been told, and the servers shut down, when
    /// the first isolator opened.
    first: Option<(bool, bool)>,
    /// A passing check since the last change.
    verified: bool,
    /// Feeds A and B live at the last check.
    found: Option<[bool; 2]>,
    /// The last Work, as judged.
    work: Option<Judged>,
    /// The first unsafe Work, as judged; one fails the sequence for good.
    first_bad: Option<Judged>,
    /// Whether UPS 1's input was ever opened; it fails the sequence for good.
    ups_opened: bool,
    /// The area checked clear since the last Work, and people told since.
    cleared: bool,
    told: bool,
    /// Power back in the right order after the last Work.
    restored_ok: bool,
    /// Whether any Restore of something isolated came out of order; it
    /// fails the sequence for good, whatever follows.
    restored_early: bool,
}

impl Run {
    fn a_live(&self) -> bool {
        !self.open[1]
    }

    fn b_live(&self) -> bool {
        !self.open[2]
    }

    fn play(seq: &[usize]) -> Self {
        let mut r = Self::default();
        for &step in seq {
            match step {
                NOTIFY => {
                    r.notified = true;
                    if r.cleared {
                        r.told = true;
                    }
                }
                SHUT => r.shut = true,
                2..=4 => {
                    let i = step - 2;
                    if i == 0 {
                        r.ups_opened = true;
                    }
                    if !r.open[i] {
                        r.open[i] = true;
                        if r.first.is_none() {
                            r.first = Some((r.notified, r.shut));
                        }
                        r.verified = false;
                    }
                }
                LOCK => {
                    let mut changed = false;
                    for (open, locked) in r.open.iter().zip(r.locked.iter_mut()) {
                        if *open && !*locked {
                            *locked = true;
                            changed = true;
                        }
                    }
                    if changed {
                        r.verified = false;
                    }
                }
                TAG => {
                    let mut changed = false;
                    for (open, tagged) in r.open.iter().zip(r.tagged.iter_mut()) {
                        if *open && !*tagged {
                            *tagged = true;
                            changed = true;
                        }
                    }
                    if changed {
                        r.verified = false;
                    }
                }
                VERIFY => {
                    let live = [r.a_live(), r.b_live()];
                    r.found = Some(live);
                    r.verified = !live[0] && !live[1];
                }
                WORK => {
                    let secured = (1..3).all(|i| !r.open[i] || (r.locked[i] && r.tagged[i]));
                    let (notified, shut) = r.first.unwrap_or((false, false));
                    let judged = Judged {
                        a_live: r.a_live(),
                        b_live: r.b_live(),
                        verified: r.verified,
                        secured,
                        notified,
                        shut,
                        isolated: r.first.is_some(),
                    };
                    if !judged.safe() && r.first_bad.is_none() {
                        r.first_bad = Some(judged);
                    }
                    r.work = Some(judged);
                    r.restored_ok = false;
                    r.cleared = false;
                    r.told = false;
                }
                CLEAR => {
                    if r.work.is_some() {
                        r.cleared = true;
                        r.told = false;
                    }
                }
                // A Restore with nothing open does nothing.
                RESTORE if r.open.iter().any(|&open| open) => {
                    let in_order = r.work.is_some() && r.cleared && r.told;
                    r.restored_early |= !in_order;
                    r.restored_ok = in_order && !r.restored_early;
                    r.open = [false; 3];
                    r.locked = [false; 3];
                    r.tagged = [false; 3];
                    r.verified = false;
                    r.found = None;
                    r.cleared = false;
                    r.told = false;
                }
                _ => {}
            }
        }
        r
    }

    /// Whether there was Work, every Work was safe, and UPS 1's input
    /// stayed closed.
    fn safe(&self) -> bool {
        self.work.is_some() && self.first_bad.is_none() && !self.ups_opened
    }

    /// Power back in the right order, and never out of it.
    fn restored(&self) -> bool {
        self.restored_ok && !self.restored_early
    }

    /// What happened, in a few words.
    fn verdict(&self) -> String {
        match self.work {
            None => "work has not started".to_owned(),
            Some(_) if self.safe() => "work started on a dead, secured and proved rack".to_owned(),
            Some(j) if j.safe() && self.first_bad.is_some() => {
                "work was done unsafely earlier in the sequence".to_owned()
            }
            Some(j) if j.safe() => "work started safely, but UPS 1's input was opened".to_owned(),
            Some(j) => match j.live() {
                "ab" => "work started with the rack live on both feeds".to_owned(),
                "a" => "work started with the rack live on feed A".to_owned(),
                "b" => "work started with the rack live on feed B".to_owned(),
                _ => "work started on a dead rack, but not by the rules".to_owned(),
            },
        }
    }

    /// The reasons under the verdict.
    fn reasons(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(found) = self.found {
            out.push(match found {
                [false, false] => "Last check: no voltage found.".to_owned(),
                [true, false] => "Last check: voltage on feed A.".to_owned(),
                [false, true] => "Last check: voltage on feed B.".to_owned(),
                [true, true] => "Last check: voltage on both feeds.".to_owned(),
            });
        }
        // The last Work if it was unsafe, else the first unsafe one.
        let bad = self.work.filter(|j| !j.safe()).or(self.first_bad);
        if let Some(j) = bad {
            if !j.verified {
                out.push("No passing check after the last isolator change.".to_owned());
            }
            if !j.secured {
                out.push("An open breaker was not both locked and tagged.".to_owned());
            }
            if !j.isolated {
                out.push("No isolator was opened.".to_owned());
            } else {
                if !j.notified {
                    out.push("Nobody was told before the first isolation.".to_owned());
                }
                if !j.shut {
                    out.push("The servers were not shut down before isolating.".to_owned());
                }
            }
        }
        if self.ups_opened {
            out.push(
                "UPS 1's input was opened: outside this work, feed A on batteries.".to_owned(),
            );
        }
        if self.restored_early {
            out.push(
                "Power came back once before the area was checked and people told.".to_owned(),
            );
        } else if self.restored_ok {
            out.push(
                "Restored: area checked, people told, locks and tags off, power back.".to_owned(),
            );
        }
        out.truncate(REASONS);
        out
    }
}

/// An isolation built step by step.
#[derive(Clone, Debug)]
pub struct Loto {
    seq: Vec<usize>,
}

impl Loto {
    pub fn new(_spec: &FigureSpec) -> Self {
        Self { seq: Vec::new() }
    }

    fn run(&self) -> Run {
        Run::play(&self.seq)
    }
}

impl Figure for Loto {
    fn size(&self) -> (u32, u32) {
        (400, 340)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let run = self.run();
        let mut svg = Svg::new();
        svg.text((8.0, 14.0), "lf-small lf-bold", "Steps: press to add");
        for (i, name) in STEPS.iter().enumerate() {
            let x = 8.0 + 64.0 * (i % 3) as f64;
            let y = 22.0 + 26.0 * (i / 3) as f64;
            svg.hit(&format!("step:{i}"), &format!("Add step: {name}"), |s| {
                s.rect((x, y, 60.0, 22.0), 4.0, "lf-bit");
                s.text((x + 30.0, y + 15.0), "lf-mid lf-small", name);
            });
        }
        // The two feeds and the rack.
        let rows = [
            ("UPS 1", "A", 1, 22.0, run.open[0]),
            ("UPS 2", "B", 2, 72.0, false),
        ];
        for (ups, name, i, y, battery) in rows {
            svg.rect((206.0, y, 56.0, 26.0), 4.0, "lf-c2");
            svg.text((234.0, y + 17.0), "lf-mid lf-small", ups);
            svg.text(
                (234.0, y + 40.0),
                "lf-mid lf-tiny lf-muted",
                if battery { "on battery" } else { "on mains" },
            );
            let open = run.open[i];
            svg.rect(
                (272.0, y, 54.0, 26.0),
                4.0,
                if open { "lf-box" } else { "lf-c3" },
            );
            svg.text(
                (299.0, y + 17.0),
                "lf-mid lf-small",
                &format!("{name} {}", if open { "open" } else { "closed" }),
            );
            let marks = match (run.locked[i], run.tagged[i]) {
                (true, true) => "lock, tag",
                (true, false) => "lock",
                (false, true) => "tag",
                (false, false) => "",
            };
            svg.text((299.0, y + 40.0), "lf-mid lf-tiny", marks);
            svg.line((262.0, y + 13.0), (272.0, y + 13.0), "lf-live");
            svg.line(
                (326.0, y + 13.0),
                (336.0, y + 13.0),
                if open { "lf-wire" } else { "lf-live" },
            );
        }
        svg.rect((336.0, 22.0, 60.0, 76.0), 4.0, "lf-box");
        svg.text((366.0, 40.0), "lf-mid lf-small lf-bold", "Rack");
        for (row, (feed, live)) in [("A", run.a_live()), ("B", run.b_live())]
            .into_iter()
            .enumerate()
        {
            svg.text(
                (366.0, 60.0 + 18.0 * row as f64),
                if live {
                    "lf-mid lf-small lf-bad"
                } else {
                    "lf-mid lf-small lf-good"
                },
                &format!("{feed} {}", if live { "live" } else { "dead" }),
            );
        }
        // The sequence.
        svg.text((8.0, 142.0), "lf-small lf-bold", "Your sequence");
        if self.seq.is_empty() {
            svg.text(
                (8.0, 158.0),
                "lf-small lf-muted",
                "Nothing yet: press a step above.",
            );
        }
        for (n, step) in self.seq.iter().enumerate() {
            svg.text(
                (8.0 + 130.0 * (n % 3) as f64, 158.0 + 14.0 * (n / 3) as f64),
                "lf-small",
                &format!("{} {}", n + 1, STEPS[*step]),
            );
        }
        // The verdict.
        svg.text(
            (8.0, 236.0),
            if run.work.is_some() && !run.safe() {
                "lf-small lf-bold lf-bad"
            } else {
                "lf-small lf-bold"
            },
            &format!("{}.", capital(&run.verdict())),
        );
        for (k, line) in run.reasons().iter().enumerate() {
            svg.text((8.0, 252.0 + 13.0 * k as f64), "lf-tiny", line);
        }
        svg.text(
            (8.0, 334.0),
            "lf-tiny lf-muted",
            "A model for awareness; appointed people isolate a real rack.",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            button("undo", "Undo the last step", !self.seq.is_empty()),
            button("clear", "Start again", !self.seq.is_empty()),
        ]
    }

    fn act(&mut self, action: &Action) {
        match action.pressed() {
            Some("undo") => {
                self.seq.pop();
            }
            Some("clear") => self.seq.clear(),
            _ => {}
        }
        if let Some(i) = action.hit("step:").and_then(|s| s.parse::<usize>().ok())
            && i < STEPS.len()
            && self.seq.len() < LONGEST
        {
            self.seq.push(i);
        }
    }

    fn readout(&self) -> String {
        let run = self.run();
        format!(
            "After {}, breaker A is {} and breaker B is {}, and {}.",
            counted(self.seq.len(), "step", "steps"),
            if run.open[1] { "open" } else { "closed" },
            if run.open[2] { "open" } else { "closed" },
            run.verdict(),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let run = self.run();
        all_wanted(goal, |key, want| match key {
            "worked" => flag(want, run.work.is_some()),
            "safe" => flag(want, run.safe()),
            "restored" => flag(want, run.restored()),
            "live" => run.work.is_some_and(|j| j.live() == want),
            _ => false,
        })
    }
}

// A rack that can tip: hall-tip.

/// The model's rack: its mass, kg (lesson 5's Rittal VX IT), and its
/// centre of mass behind the front edge, m.
const RACK_KG: f64 = 138.0;
const RACK_BACK: f64 = 0.5;
/// A device's centre of mass behind the edge when in, and ahead of it
/// when out on its rails, m (the model's).
const DEVICE_BACK: f64 = 0.45;
const DEVICE_AHEAD: f64 = 0.45;
/// The bays' centres above the floor, m (the model's).
const BAY_M: [f64; 4] = [0.3, 0.8, 1.3, 1.8];
/// How far the anti-tip feet move the edge forwards, m (the model's).
const FOOT_M: f64 = 0.1;
/// A pull on the device that is out, at its height, N (the model's).
const PULL_N: f64 = 200.0;
/// Bays 1 to 3 hold this, kg (the model's, about lesson 5's node).
const LOW_KG: f64 = 40.0;

/// The moments about the front edge, holding and turning, N m.
fn moments(feet: bool, top: u32, loaded: [bool; 4], out: Option<usize>) -> (f64, f64) {
    let edge = if feet { FOOT_M } else { 0.0 };
    let mut hold = RACK_KG * G * (RACK_BACK + edge);
    let mut turn = 0.0;
    for (bay, &here) in loaded.iter().enumerate() {
        if !here {
            continue;
        }
        let kg = if bay == 3 { f64::from(top) } else { LOW_KG };
        if out == Some(bay) {
            let ahead = DEVICE_AHEAD - edge;
            if ahead > 0.0 {
                turn += kg * G * ahead;
            } else {
                hold -= kg * G * ahead;
            }
            turn += PULL_N * BAY_M[bay];
        } else {
            hold += kg * G * (DEVICE_BACK + edge);
        }
    }
    (hold, turn)
}

/// Every order of the four bays.
fn orders() -> Vec<[usize; 4]> {
    let mut all = Vec::new();
    for a in 0..4 {
        for b in 0..4 {
            for c in 0..4 {
                for d in 0..4 {
                    let order = [a, b, c, d];
                    if (0..4).all(|i| order.iter().filter(|&&x| x == i).count() == 1) {
                        all.push(order);
                    }
                }
            }
        }
    }
    all
}

/// Whether loading the bays in `order` never tips the rack.
fn loads_safely(order: [usize; 4], top: u32, feet: bool) -> bool {
    let mut loaded = [false; 4];
    order.iter().all(|&bay| {
        loaded[bay] = true;
        let (hold, turn) = moments(feet, top, loaded, Some(bay));
        hold >= turn
    })
}

/// A rack, its four bays, its feet and one device out.
#[derive(Clone, Debug)]
pub struct Tip {
    feet: bool,
    top: u32,
    loaded: [bool; 4],
    out: Option<usize>,
    /// The bays loaded since the rack was last emptied or filled.
    order: Vec<usize>,
    /// The bay whose loading tipped the rack.
    tipped: Option<usize>,
    /// Whether every loading had the feet on.
    feet_all: bool,
}

impl Tip {
    pub fn new(spec: &FigureSpec) -> Self {
        let empty = spec.flag("empty");
        Self {
            feet: spec.text("feet", "1") != "0",
            top: stop(spec.number("top", 40.0), 10, 200),
            loaded: [!empty; 4],
            out: None,
            order: Vec::new(),
            tipped: None,
            feet_all: true,
        }
    }

    /// The heaviest top device, kg, that may be out with the rack
    /// otherwise empty (or with bays 1 to 3 loaded) and still stand.
    fn heaviest(feet: bool, below: bool) -> u32 {
        (10..=200)
            .filter(|&top| {
                let (hold, turn) = moments(feet, top, [below, below, below, true], Some(3));
                hold >= turn
            })
            .max()
            .unwrap_or(0)
    }

    fn now(&self) -> (f64, f64) {
        moments(self.feet, self.top, self.loaded, self.out)
    }

    fn kg(&self, bay: usize) -> f64 {
        if bay == 3 {
            f64::from(self.top)
        } else {
            LOW_KG
        }
    }

    fn restart(&mut self, full: bool) {
        self.loaded = [full; 4];
        self.out = None;
        self.order.clear();
        self.tipped = None;
        self.feet_all = true;
    }

    fn press(&mut self, bay: usize) {
        if self.loaded[bay] {
            self.out = if self.out == Some(bay) {
                None
            } else {
                Some(bay)
            };
            return;
        }
        self.out = None;
        let mut with = self.loaded;
        with[bay] = true;
        let (hold, turn) = moments(self.feet, self.top, with, Some(bay));
        self.feet_all &= self.feet;
        if hold >= turn {
            self.loaded = with;
            self.order.push(bay);
        } else {
            self.tipped = Some(bay);
        }
    }
}

impl Figure for Tip {
    fn size(&self) -> (u32, u32) {
        (400, 340)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let edge = 210.0 + if self.feet { FOOT_M * 100.0 } else { 0.0 };
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            if self.feet {
                "Feet on: the edge is 0.1 m further forward"
            } else {
                "Feet off: the edge is the rack's front"
            },
        );
        svg.text(
            (8.0, 34.0),
            "lf-tiny lf-muted",
            "Rack 138 kg, centre 0.5 m behind its front; pull 200 N",
        );
        svg.rect((110.0, 60.0, 100.0, 202.0), 2.0, "lf-box");
        svg.line((20.0, 262.0), (390.0, 262.0), "lf-line");
        if self.feet {
            svg.rect((200.0, 254.0, 20.0, 8.0), 2.0, "lf-c2");
        }
        svg.path(&format!("M{edge} 262 l-5 9 h10 z"), "lf-on");
        svg.text((edge, 284.0), "lf-mid lf-tiny", "tipping edge");
        for (bay, height) in BAY_M.iter().enumerate() {
            let cy = 262.0 - height * 100.0;
            let y = cy - 17.0;
            let out = self.out == Some(bay);
            let x = if out { 210.0 } else { 120.0 };
            let here = self.loaded[bay];
            svg.text(
                (104.0, cy + 4.0),
                "lf-end lf-small",
                &format!("Bay {}", bay + 1),
            );
            let label = if !here {
                format!("Bay {}: slide a device in", bay + 1)
            } else if out {
                format!("Bay {}: push the device back", bay + 1)
            } else {
                format!("Bay {}: pull the device out", bay + 1)
            };
            let kg = self.kg(bay);
            svg.hit(&format!("bay:{bay}"), &label, |s| {
                s.rect((120.0, y, 90.0, 34.0), 3.0, "lf-clear");
                if here {
                    s.rect(
                        (x, y, 90.0, 34.0),
                        3.0,
                        if out { "lf-c1 lf-chosen" } else { "lf-c1" },
                    );
                    s.text(
                        (x + 45.0, cy + 4.0),
                        "lf-mid lf-small",
                        &format!("{} kg", tidy(kg, 0)),
                    );
                } else {
                    s.rect((120.0, y, 90.0, 34.0), 3.0, "lf-soft");
                    s.text((165.0, cy + 4.0), "lf-mid lf-tiny lf-muted", "empty");
                }
            });
            if out && here {
                svg.arrow((300.0, cy), (338.0, cy), "lf-accent-line");
                svg.text((342.0, cy + 4.0), "lf-tiny", "200 N");
            }
        }
        let (hold, turn) = self.now();
        svg.text(
            (8.0, 300.0),
            if hold >= turn {
                "lf-small"
            } else {
                "lf-small lf-bad"
            },
            &format!(
                "Holding {} N m, turning {} N m: {}",
                whole(hold),
                whole(turn),
                if hold >= turn { "it stands" } else { "it tips" },
            ),
        );
        let log = if let Some(bay) = self.tipped {
            format!("It tipped as bay {} went in; press Empty.", bay + 1)
        } else if self.order.is_empty() {
            "Press a bay to load it, pull it out or push it back.".to_owned()
        } else {
            let list: Vec<String> = self.order.iter().map(|b| (b + 1).to_string()).collect();
            format!("Loaded in the order {}", list.join(", "))
        };
        svg.text(
            (8.0, 316.0),
            if self.tipped.is_some() {
                "lf-small lf-bad"
            } else {
                "lf-small"
            },
            &log,
        );
        svg.text(
            (8.0, 334.0),
            "lf-tiny lf-muted",
            "Statics only: floor, castors, jolts and the maker's rating are not in it.",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            toggle("feet", "Anti-tip feet", self.feet),
            slider(
                "top",
                "Top device",
                (10.0, 200.0, 1.0),
                f64::from(self.top),
                format!("{} kg", self.top),
            ),
            button("empty", "Empty the rack", true),
            button("full", "Fill all four bays", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        match action.pressed() {
            Some("feet") => self.feet = !self.feet,
            Some("empty") => self.restart(false),
            Some("full") => self.restart(true),
            _ => {}
        }
        if let Some(v) = action.set("top") {
            let top = stop(v, 10, 200);
            if top != self.top {
                self.top = top;
                self.order.clear();
                self.tipped = None;
                self.feet_all = true;
            }
        }
        if let Some(bay) = action.hit("bay:").and_then(|s| s.parse::<usize>().ok())
            && bay < 4
        {
            self.press(bay);
        }
    }

    fn readout(&self) -> String {
        let (hold, turn) = self.now();
        let loaded = self.loaded.iter().filter(|&&b| b).count();
        format!(
            "With the feet {}, a {} kg top device, {} loaded and {}, the rack is held by {} N m and turned by {} N m about its front edge, so it {}.",
            if self.feet { "on" } else { "off" },
            self.top,
            counted(loaded, "bay", "bays"),
            match self.out {
                Some(bay) => format!("bay {}'s device out on its rails", bay + 1),
                None => "nothing out".to_owned(),
            },
            whole(hold),
            whole(turn),
            if hold >= turn { "stands" } else { "tips" },
        )
    }

    #[allow(clippy::cast_precision_loss)]
    fn reached(&self, goal: &str) -> bool {
        let (hold, turn) = self.now();
        all_wanted(goal, |key, want| match key {
            "alone" => flag(want, self.loaded == [false, false, false, true]),
            "out" => is(want, self.out.map_or(0.0, |b| (b + 1) as f64)),
            "feet" => flag(want, self.feet),
            "top" => is(want, f64::from(self.top)),
            "stands" => flag(want, hold >= turn),
            "loadedin" => is(want, self.order.len() as f64),
            "tipped" => flag(want, self.tipped.is_some()),
            "feetall" => flag(want, self.feet_all),
            _ => false,
        })
    }
}

// A day of noise: hall-noise.

/// The model's levels, dB(A): hot aisle, cold aisle, office.
const HOT_DB: f64 = 88.0;
const COLD_DB: f64 = 80.0;
const OFFICE_DB: f64 = 60.0;

/// L_EX,8h of a day with `hot` and `cold` quarter hours in the aisles,
/// the office filling the rest of eight hours, and `att` dB taken off
/// the aisles' levels by protectors.
fn exposure(hot: u32, cold: u32, att: f64) -> f64 {
    let (h, c) = (f64::from(hot) / 4.0, f64::from(cold) / 4.0);
    let office = (8.0 - h - c).max(0.0);
    let energy = h / 8.0 * 10_f64.powf((HOT_DB - att) / 10.0)
        + c / 8.0 * 10_f64.powf((COLD_DB - att) / 10.0)
        + office / 8.0 * 10_f64.powf(OFFICE_DB / 10.0);
    10.0 * energy.log10()
}

/// Whether `db` is at or above the lower action value (to rounding).
fn reaches_lower(db: f64) -> bool {
    db >= LOWER_DB - 1e-9
}

/// A person's day in the hall.
#[derive(Clone, Debug)]
pub struct Noise {
    hot: u32,
    cold: u32,
    att: u32,
}

impl Noise {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            hot: stop(spec.number("hot", 2.0) * 4.0, 0, 32),
            cold: stop(spec.number("cold", 1.0) * 4.0, 0, 32),
            att: stop(spec.number("att", 0.0), 0, 30),
        }
    }

    fn bare(&self) -> f64 {
        exposure(self.hot, self.cold, 0.0)
    }

    fn worn(&self) -> f64 {
        exposure(self.hot, self.cold, f64::from(self.att))
    }

    /// The longest hot-aisle stay, quarter hours, below the lower action
    /// value with `cold` quarter hours in the cold aisle.
    fn longest(cold: u32) -> u32 {
        (0..=32)
            .filter(|&q| !reaches_lower(exposure(q, cold, 0.0)))
            .max()
            .unwrap_or(0)
    }
}

impl Figure for Noise {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 14.0),
            "lf-small lf-bold",
            "One day, at the model's levels",
        );
        let office = 32_u32.saturating_sub(self.hot + self.cold);
        let rows = [
            ("Hot aisle", HOT_DB, self.hot, "lf-fill-bad"),
            ("Cold aisle", COLD_DB, self.cold, "lf-c3"),
            ("Office", OFFICE_DB, office, "lf-c2"),
        ];
        for (k, (name, level, q, class)) in rows.into_iter().enumerate() {
            let y = 36.0 + 28.0 * f64::from(u8::try_from(k).unwrap_or(0));
            svg.text((8.0, y), "lf-small lf-bold", name);
            svg.text((92.0, y), "lf-small", &format!("{} dB(A)", tidy(level, 0)));
            svg.text((170.0, y), "lf-small", &hours(q));
            svg.rect((250.0, y - 11.0, 140.0, 14.0), 2.0, "lf-box");
            let w = 140.0 * (f64::from(q) / 32.0).min(1.0);
            if w > 0.0 {
                svg.rect((250.0, y - 11.0, w, 14.0), 2.0, class);
            }
        }
        let bare = self.bare();
        let worn = self.worn();
        let at = |db: f64| 40.0 + 8.5 * (db.clamp(60.0, 100.0) - 60.0);
        svg.text(
            (8.0, 132.0),
            "lf-small",
            &format!(
                "Without protectors: {} dB(A), against 80 and 85",
                tidy(bare, 1)
            ),
        );
        svg.line((40.0, 146.0), (380.0, 146.0), "lf-rule");
        for db in [LOWER_DB, UPPER_DB] {
            svg.line((at(db), 140.0), (at(db), 152.0), "lf-line");
            svg.text((at(db), 164.0), "lf-mid lf-tiny", &tidy(db, 0));
        }
        svg.circle((at(bare), 146.0), 5.0, "lf-on");
        svg.text(
            (8.0, 186.0),
            "lf-small",
            &format!(
                "With {} dB of attenuation: {} dB(A), against the limit 87",
                self.att,
                tidy(worn, 1)
            ),
        );
        svg.line((40.0, 200.0), (380.0, 200.0), "lf-rule");
        svg.line((at(LIMIT_DB), 194.0), (at(LIMIT_DB), 206.0), "lf-line");
        svg.text((at(LIMIT_DB), 218.0), "lf-mid lf-tiny", "87");
        svg.circle((at(worn), 200.0), 5.0, "lf-on");
        let lower = if reaches_lower(bare) {
            "At or above 80: information and training owed."
        } else {
            "Below 80: no action value reached."
        };
        let upper = if bare >= UPPER_DB {
            "At or above 85: protectors must be worn."
        } else {
            "Below 85: wearing them is not yet required."
        };
        let limit = if worn > LIMIT_DB {
            "Over the limit of 87 even with protectors."
        } else {
            "Within the limit of 87 with protectors."
        };
        svg.text(
            (8.0, 238.0),
            if reaches_lower(bare) {
                "lf-small lf-warn"
            } else {
                "lf-small"
            },
            lower,
        );
        svg.text(
            (8.0, 254.0),
            if bare >= UPPER_DB {
                "lf-small lf-warn"
            } else {
                "lf-small"
            },
            upper,
        );
        svg.text(
            (8.0, 270.0),
            if worn > LIMIT_DB {
                "lf-small lf-bad"
            } else {
                "lf-small"
            },
            limit,
        );
        svg.text(
            (8.0, 290.0),
            "lf-tiny lf-muted",
            "Action values ignore protectors; the limit counts them (Art. 3(2)).",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "hot",
                "Hot aisle",
                (0.0, 8.0, 0.25),
                f64::from(self.hot) / 4.0,
                hours(self.hot),
            ),
            slider(
                "cold",
                "Cold aisle",
                (0.0, 8.0, 0.25),
                f64::from(self.cold) / 4.0,
                hours(self.cold),
            ),
            slider(
                "att",
                "Protectors' attenuation",
                (0.0, 30.0, 1.0),
                f64::from(self.att),
                format!("{} dB", self.att),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("hot") {
            self.hot = stop(v * 4.0, 0, 32);
        }
        if let Some(v) = action.set("cold") {
            self.cold = stop(v * 4.0, 0, 32);
        }
        if let Some(v) = action.set("att") {
            self.att = stop(v, 0, 30);
        }
    }

    fn readout(&self) -> String {
        let bare = self.bare();
        format!(
            "{} in the hot aisle and {} in the cold aisle give an L_EX,8h of {} dB(A) without protectors, {} the lower action value of 80, and {} dB(A) with {} dB of attenuation against the limit of 87.",
            hours(self.hot),
            hours(self.cold),
            tidy(bare, 1),
            if reaches_lower(bare) {
                "at or above"
            } else {
                "below"
            },
            tidy(self.worn(), 1),
            self.att,
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "cold" => is(want, f64::from(self.cold) / 4.0),
            "hot" => is(want, f64::from(self.hot) / 4.0),
            "longest" => flag(want, self.hot == Self::longest(self.cold)),
            _ => false,
        })
    }
}

// An oxygen-reduced room: hall-gas.

/// DGUV Information 205-006's class of a room at `o2` tenths of a
/// percent of oxygen: `None` for ordinary air.
fn class(o2: u32) -> Option<u32> {
    match o2 {
        209.. => None,
        170..=208 => Some(0),
        150..=169 => Some(1),
        130..=149 => Some(2),
        _ => Some(3),
    }
}

/// The model's low-oxygen evacuation alarm sounds below this, tenths of
/// a percent: the end of the document's table, not a room's set level.
const LOW_ALARM: u32 = 130;
/// The Dutch Arbobesluit's article 3.5g: below 18% oxygen by volume, a
/// danger of asphyxiation; tenths of a percent.
const DUTCH_LINE: u32 = 180;

/// A person in an oxygen-reduced room.
#[derive(Clone, Debug)]
pub struct Gas {
    /// Oxygen, tenths of a percent by volume.
    o2: u32,
    /// Time inside, quarter hours.
    inside: u32,
    exam: bool,
    alarm: bool,
}

impl Gas {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            o2: stop(spec.number("o2", 15.5) * 10.0, 100, 209),
            inside: stop(spec.number("hours", 1.0) * 4.0, 0, 24),
            exam: spec.flag("exam"),
            alarm: spec.flag("alarm"),
        }
    }

    /// Whether the document lets this person be in the room at all.
    fn entry(&self) -> bool {
        match class(self.o2) {
            None | Some(0) => true,
            Some(1 | 2) => self.exam,
            _ => false,
        }
    }

    /// Whether the document's break is due.
    fn break_due(&self) -> bool {
        match class(self.o2) {
            Some(1) => self.inside >= 16,
            Some(2) => self.inside >= 8,
            _ => false,
        }
    }

    fn allowed(&self) -> bool {
        self.entry() && !self.break_due()
    }

    /// Whether the model's low-oxygen evacuation alarm sounds.
    fn low(&self) -> bool {
        self.o2 < LOW_ALARM
    }

    /// Whether an alarm sounds: the switch, or the low-oxygen alarm.
    fn sounding(&self) -> bool {
        self.alarm || self.low()
    }

    fn headline(&self) -> &'static str {
        if self.low() {
            "Low-oxygen alarm: leave the room at once."
        } else if self.alarm {
            "Alarm: leave the room at once."
        } else if !self.entry() {
            "No entry: this class needs the examination."
        } else if self.break_due() {
            "Break due: 30 minutes or more outside."
        } else if self.o2 < DUTCH_LINE {
            "The German document's conditions are met."
        } else {
            "The document's conditions are met."
        }
    }

    fn rules(&self) -> [&'static str; 2] {
        match class(self.o2) {
            None => ["20.9%: ordinary air, not a reduced room.", ""],
            Some(0) => [
                "Class 0 (below 20.9 down to 17.0%): instructed persons.",
                "",
            ],
            Some(1) => [
                "Class 1 (below 17.0 down to 15.0%): examination and instruction;",
                "a 30-minute break outside after 4 hours.",
            ],
            Some(2) => [
                "Class 2 (below 15.0 down to 13.0%): examination and instruction;",
                "a break of at least 30 minutes after 2 hours.",
            ],
            _ => [
                "Below 13.0%: outside the document; entry only with breathing",
                "apparatus independent of the room's air (see DGUV G 26).",
            ],
        }
    }
}

impl Figure for Gas {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 14.0),
            "lf-small lf-bold",
            "Oxygen-reduced room, DGUV 205-006 bands",
        );
        let at = |tenths: u32| 20.0 + 360.0 * f64::from(tenths.saturating_sub(100)) / 110.0;
        let bands = [
            (100, 130, "Class 3", "lf-fill-bad"),
            (130, 150, "Class 2", "lf-fill-warn"),
            (150, 170, "Class 1", "lf-c4"),
            (170, 209, "Class 0", "lf-soft"),
        ];
        for (lo, hi, name, look) in bands {
            svg.rect((at(lo), 40.0, at(hi) - at(lo), 40.0), 0.0, look);
            svg.text(((at(lo) + at(hi)) / 2.0, 64.0), "lf-mid lf-small", name);
        }
        for (tenths, label) in [
            (100, "10"),
            (130, "13"),
            (150, "15"),
            (170, "17"),
            (209, "20.9"),
        ] {
            svg.text((at(tenths), 96.0), "lf-mid lf-tiny", label);
        }
        let nl = at(DUTCH_LINE);
        svg.line((nl, 40.0), (nl, 104.0), "lf-line lf-dash");
        svg.text((nl, 112.0), "lf-mid lf-tiny", "18: NL Arbobesluit 3.5g");
        let x = at(self.o2);
        svg.line((x, 34.0), (x, 86.0), "lf-accent-line");
        svg.text(
            (x.clamp(40.0, 360.0), 30.0),
            "lf-mid lf-small lf-bold",
            &format!("{}% O2", tidy(f64::from(self.o2) / 10.0, 1)),
        );
        svg.text(
            (8.0, 132.0),
            "lf-small",
            &format!(
                "Inside for {}, examination {}",
                hours(self.inside),
                if self.exam { "done" } else { "not done" }
            ),
        );
        svg.text(
            (8.0, 150.0),
            if self.sounding() {
                "lf-small lf-bad"
            } else {
                "lf-small"
            },
            if self.low() {
                "Alarm: sounding (low oxygen)"
            } else if self.alarm {
                "Alarm: sounding"
            } else {
                "Alarm: quiet"
            },
        );
        let bad = self.sounding() || !self.allowed();
        svg.text(
            (8.0, 172.0),
            if bad {
                "lf-small lf-bold lf-bad"
            } else if self.o2 < DUTCH_LINE {
                "lf-small lf-bold"
            } else {
                "lf-small lf-bold lf-good"
            },
            self.headline(),
        );
        let [first, second] = self.rules();
        svg.text((8.0, 192.0), "lf-tiny", first);
        svg.text((8.0, 206.0), "lf-tiny", second);
        svg.text(
            (8.0, 220.0),
            "lf-tiny",
            "On an alarm, the document says to leave the room at once.",
        );
        svg.text(
            (8.0, 234.0),
            "lf-tiny",
            "The model alarms below 13.0%; a real room's level is its operator's.",
        );
        if self.o2 < DUTCH_LINE {
            svg.text(
                (8.0, 248.0),
                "lf-tiny lf-bold",
                "Below 18%: in the NL, Arbobesluit 3.5g applies.",
            );
        }
        svg.text(
            (8.0, 270.0),
            "lf-tiny lf-muted",
            "Bands and rules: DGUV Information 205-006 (2019), up to 700 m.",
        );
        svg.text(
            (8.0, 286.0),
            "lf-tiny lf-muted",
            "German guidance; a site's own rules decide.",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "o2",
                "Oxygen",
                (10.0, 20.9, 0.1),
                f64::from(self.o2) / 10.0,
                format!("{}%", tidy(f64::from(self.o2) / 10.0, 1)),
            ),
            slider(
                "hours",
                "Time inside",
                (0.0, 6.0, 0.25),
                f64::from(self.inside) / 4.0,
                hours(self.inside),
            ),
            toggle("exam", "Examination done", self.exam),
            toggle("alarm", "Alarm", self.alarm),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("o2") {
            self.o2 = stop(v * 10.0, 100, 209);
        }
        if let Some(v) = action.set("hours") {
            self.inside = stop(v * 4.0, 0, 24);
        }
        match action.pressed() {
            Some("exam") => self.exam = !self.exam,
            Some("alarm") => self.alarm = !self.alarm,
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let place = match class(self.o2) {
            None => "ordinary air".to_owned(),
            Some(c) => format!("class {c}"),
        };
        format!(
            "At {}% oxygen ({place}), after {} inside, {} the examination and with the alarm {}, the verdict is: {}",
            tidy(f64::from(self.o2) / 10.0, 1),
            hours(self.inside),
            if self.exam { "with" } else { "without" },
            if self.sounding() { "sounding" } else { "quiet" },
            self.headline(),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "leave" => flag(want, self.sounding()),
            "allowed" => flag(want, self.allowed()),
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

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    fn texts() -> String {
        safety()
            .steps
            .iter()
            .filter_map(|s| match s {
                learn_types::Step::Text { body } => Some(body.clone()),
                learn_types::Step::Figure { caption, .. } => Some(caption.clone()),
                learn_types::Step::Question(q) => Some(format!("{} {}", q.prompt, q.explain)),
                learn_types::Step::Do { .. } => None,
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn the_shape_of_the_lesson() {
        let lesson = safety();
        assert!((22..=25).contains(&lesson.steps.len()));
        assert_eq!(lesson.questions().count(), 10);
        let text = texts();
        assert!(!text.contains('\u{2014}') && !text.contains('\u{2013}'));
        assert!(text.contains("It is not a qualification."));
        assert!(!text.contains("lesson 6") && !text.contains("Lesson 6"));
        match lesson.steps.last() {
            Some(learn_types::Step::Text { body }) => {
                assert!(body.starts_with("**What you can do now**"));
                assert!(body.ends_with("Next: the lab, on your own machines."));
            }
            _ => panic!("the lesson ends with text"),
        }
        // Never more than two text steps in a row, and a question after
        // every figure.
        let mut run = 0;
        for (i, step) in lesson.steps.iter().enumerate() {
            if matches!(step, learn_types::Step::Text { .. }) {
                run += 1;
                assert!(run <= 2, "three texts in a row at {i}");
            } else {
                run = 0;
            }
            if matches!(step, learn_types::Step::Figure { .. }) {
                assert!(matches!(
                    lesson.steps.get(i + 1),
                    Some(learn_types::Step::Question(_))
                ));
            }
        }
    }

    #[test]
    fn the_numbers_of_the_text() {
        // Lifting.
        assert_eq!(people(DGX_KG, NIOSH_KG), 8);
        assert_eq!(tidy(DGX_KG / NIOSH_KG, 1), "7.3");
        assert_eq!(tidy(DGX_KG / 7.0, 0), "24");
        // Moments.
        assert_eq!(tidy(DGX_KG * G * DEVICE_AHEAD, 1), "741.4");
        assert_eq!(tidy(RACK_KG * G * RACK_BACK, 0), "677");
        assert_eq!(tidy(DGX_KG * DEVICE_AHEAD, 1), "75.6");
        assert_eq!(tidy(71.0 * G * DEVICE_AHEAD, 0), "313");
        assert_eq!(tidy(PULL_N * BAY_M[3], 0), "360");
        let (_, turn) = moments(false, 71, [false, false, false, true], Some(3));
        assert_eq!(tidy(turn, 0), "673");
        let (_, turn) = moments(false, 72, [false, false, false, true], Some(3));
        assert_eq!(tidy(turn, 0), "678");
        assert_eq!(
            tidy((RACK_KG * G * RACK_BACK / (G * DEVICE_AHEAD)).floor(), 0),
            "153"
        );
        let (hold, turn) = moments(true, 168, [false, false, false, true], Some(3));
        assert_eq!(
            (tidy(turn, 0), tidy(hold, 0)),
            ("937".to_owned(), "812".to_owned())
        );
        // Noise.
        assert_eq!(tidy(exposure(8, 4, 0.0), 1), "82.3");
        assert_eq!(tidy((2.0 * 88.0 + 80.0 + 5.0 * 60.0) / 8.0, 1), "69.5");
        assert_eq!(tidy(exposure(5, 0, 0.0), 2), "79.98");
        assert_eq!(tidy(exposure(6, 0, 0.0), 2), "80.76");
        assert_eq!(tidy(10_f64.powf(0.8), 1), "6.3");
        assert_eq!(
            tidy(100.0 / 8.0 * 10_f64.powf((93.0 - UPPER_DB) / 10.0), 0),
            "79"
        );
        let text = texts();
        for want in [
            "8: 168 kg / 23 kg = 7.3, so 8.",
            "About 741.4 N m",
            "= 677 N m",
            "71 kg. Holding",
            "313 + 360 = 673 N m",
            "at 72 kg it is 678 N m",
            "it would hold 153 kg",
            "holds 131 kg",
            "the feet off, 191 kg",
            "18 of the 24",
            "= 937 N m against",
            "= 812 N m",
            "only the 6 orders",
            "82.3 dB(A): 10",
            "carry 92% of the energy",
            "The tempting 69.5",
            "1 h 15 min: 10",
            "= 79.98 dB(A); at 1 h 30 min it is 80.76",
            "break-even is 1.26 hours",
            "6.3 times",
            "the sum gives 79",
            "28\u{202f}800 seconds",
            "potential of 3\u{202f}220",
        ] {
            assert!(text.contains(want), "{want}");
        }
    }

    #[test]
    fn an_isolation_needs_every_step() {
        let (ups, a, b) = (2, 3, 4);
        let good = [
            NOTIFY, SHUT, a, b, LOCK, TAG, VERIFY, WORK, CLEAR, NOTIFY, RESTORE,
        ];
        let goal = "worked=1&safe=1&restored=1";
        let play = |seq: &[usize]| {
            let mut f = Loto::new(&fig("hall-loto"));
            for s in seq {
                f.act(&hit(&format!("step:{s}")));
            }
            f
        };
        let f = play(&good);
        assert!(f.reached(goal));
        assert!(f.readout().contains("11 steps"));
        assert!(f.draw().contains("Restored: area checked, people told"));
        // Leave any one out and it fails.
        for skip in 0..good.len() {
            let seq: Vec<usize> = good
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != skip)
                .map(|(_, s)| *s)
                .collect();
            assert!(!play(&seq).reached(goal), "{skip}");
        }
        // A check before the locks and tags does not count; telling
        // people or shutting down after the first isolation does not
        // either; nor does telling people before the area is cleared.
        assert!(
            !play(&[
                NOTIFY, SHUT, a, b, VERIFY, LOCK, TAG, WORK, CLEAR, NOTIFY, RESTORE
            ])
            .reached(goal)
        );
        assert!(
            !play(&[
                SHUT, a, NOTIFY, b, LOCK, TAG, VERIFY, WORK, CLEAR, NOTIFY, RESTORE
            ])
            .reached(goal)
        );
        assert!(
            !play(&[
                NOTIFY, a, SHUT, b, LOCK, TAG, VERIFY, WORK, CLEAR, NOTIFY, RESTORE
            ])
            .reached(goal)
        );
        let early = play(&[
            NOTIFY, SHUT, a, b, LOCK, TAG, VERIFY, WORK, NOTIFY, CLEAR, RESTORE,
        ]);
        assert!(!early.reached(goal) && early.reached("worked=1&safe=1"));
        assert!(early.draw().contains("Power came back once before"));
        // A Restore out of order fails for good, whatever follows: the
        // second check's two, one after Work and one before any.
        for seq in [
            vec![
                NOTIFY, SHUT, a, b, LOCK, TAG, VERIFY, WORK, RESTORE, CLEAR, NOTIFY, RESTORE,
            ],
            vec![
                NOTIFY, SHUT, a, LOCK, RESTORE, a, b, LOCK, TAG, VERIFY, WORK, CLEAR, NOTIFY,
                RESTORE,
            ],
        ] {
            let f = play(&seq);
            assert!(
                !f.reached("restored=1") && f.reached("worked=1&safe=1"),
                "{seq:?}"
            );
            assert!(f.draw().contains("Power came back once before"), "{seq:?}");
        }
        // A Restore with nothing open does nothing, first or last.
        let mut seq = vec![RESTORE];
        seq.extend(good);
        assert!(play(&seq).reached(goal));
        let mut seq = good.to_vec();
        seq.push(RESTORE);
        assert!(play(&seq).reached(goal));
        // Opening UPS 1's input fails the sequence, and says why.
        let f = play(&[
            NOTIFY, SHUT, ups, a, b, LOCK, TAG, VERIFY, WORK, CLEAR, NOTIFY, RESTORE,
        ]);
        assert!(!f.reached(goal) && !f.reached("safe=1") && f.reached("restored=1"));
        let drawn = f.draw();
        assert!(drawn.contains("input was opened: outside this work"));
        assert!(drawn.contains("safely, but UPS 1"));
        // Work with nothing opened says so, and nothing about the order.
        let drawn = play(&[NOTIFY, SHUT, WORK]).draw();
        assert!(drawn.contains("No isolator was opened."));
        assert!(!drawn.contains("Nobody was told") && !drawn.contains("not shut down"));
        // Live work anywhere fails the sequence: the fact-check's two.
        for seq in [
            vec![WORK, NOTIFY, a, b, LOCK, TAG, VERIFY, WORK, RESTORE],
            vec![NOTIFY, a, WORK, b, LOCK, TAG, VERIFY, WORK, RESTORE],
            vec![
                WORK, NOTIFY, SHUT, a, b, LOCK, TAG, VERIFY, WORK, CLEAR, NOTIFY, RESTORE,
            ],
            vec![
                NOTIFY, SHUT, a, WORK, b, LOCK, TAG, VERIFY, WORK, CLEAR, NOTIFY, RESTORE,
            ],
        ] {
            let f = play(&seq);
            assert!(!f.reached(goal) && !f.reached("safe=1"), "{seq:?}");
        }
        let f = play(&[
            WORK, NOTIFY, SHUT, a, b, LOCK, TAG, VERIFY, WORK, CLEAR, NOTIFY, RESTORE,
        ]);
        let drawn = f.draw();
        assert!(drawn.contains("Work was done unsafely earlier"));
        assert!(drawn.contains("No passing check") && drawn.contains("No isolator was opened."));
        // One or two steps inserted anywhere into the answer: no sequence
        // that reaches the goal holds a Restore of something open other
        // than the final one in order (Work, then Clear area, then
        // Notify). The counts are the Python port's.
        let bad_restore = |seq: &[usize]| {
            let mut opened = false;
            let mut last_work = None;
            for (i, &s) in seq.iter().enumerate() {
                opened |= (2..=4).contains(&s);
                if s == WORK {
                    last_work = Some(i);
                }
                if s == RESTORE && opened {
                    let in_order = last_work.is_some_and(|w| {
                        let after = &seq[w + 1..i];
                        !after.contains(&RESTORE)
                            && after
                                .iter()
                                .position(|&x| x == CLEAR)
                                .is_some_and(|c| after[c + 1..].contains(&NOTIFY))
                    });
                    if !in_order {
                        return true;
                    }
                    opened = false;
                }
            }
            false
        };
        let mut level = std::collections::BTreeSet::from([good.to_vec()]);
        for (extra, (count, reaching)) in [(121, 87), (7931, 4105)].into_iter().enumerate() {
            let mut next = std::collections::BTreeSet::new();
            for seq in &level {
                for pos in 0..=seq.len() {
                    for s in 0..STEPS.len() {
                        let mut longer = seq.clone();
                        longer.insert(pos, s);
                        next.insert(longer);
                    }
                }
            }
            let mut reached = 0;
            for seq in &next {
                if (Loto { seq: seq.clone() }).reached(goal) {
                    reached += 1;
                    assert!(!bad_restore(seq), "{seq:?}");
                }
            }
            assert_eq!((next.len(), reached), (count, reaching), "{extra}");
            level = next;
        }
        // The UPS's input changes nothing at the rack.
        let run = play(&[NOTIFY, SHUT, ups, b, LOCK, TAG, VERIFY, WORK]).run();
        assert_eq!(run.work.map(Judged::live), Some("a"));
        let run = play(&[NOTIFY, SHUT, ups, LOCK, TAG, WORK]).run();
        assert_eq!(run.work.map(Judged::live), Some("ab"));
        // No sequence of five or fewer steps reaches the goal, none with
        // an unsafe Work does, and the omission is exactly feed A open
        // and feed B closed at the last Work.
        let mut seq = Vec::new();
        fn walk(seq: &mut Vec<usize>, goal: &str) {
            let run = Run::play(seq);
            let f = Loto { seq: seq.clone() };
            assert!(!f.reached(goal), "{seq:?}");
            if run.first_bad.is_some() || run.ups_opened {
                assert!(!f.reached("safe=1"), "{seq:?}");
            }
            let b_only = run.work.is_some_and(|j| !j.a_live && j.b_live);
            assert_eq!(f.reached("worked=1&live=b"), b_only, "{seq:?}");
            if seq.len() < 5 {
                for s in 0..STEPS.len() {
                    seq.push(s);
                    walk(seq, goal);
                    seq.pop();
                }
            }
        }
        walk(&mut seq, goal);
        // The omission goal, with a check that finds feed B.
        let f = play(&[NOTIFY, SHUT, a, LOCK, TAG, VERIFY, WORK]);
        assert!(f.reached("worked=1&live=b"));
        assert!(f.draw().contains("voltage on feed B"));
        // Undo and clear, and the longest sequence.
        let mut f = play(&[0; 20]);
        assert_eq!(f.seq.len(), LONGEST);
        f.act(&press("undo"));
        assert_eq!(f.seq.len(), LONGEST - 1);
        f.act(&press("clear"));
        assert!(f.seq.is_empty());
    }

    #[test]
    fn the_rack_tips_by_its_moments() {
        // The heaviest top device out, over every mass the slider has.
        for top in 10..=200 {
            let alone = moments(false, top, [false, false, false, true], Some(3));
            assert_eq!(alone.0 >= alone.1, top <= 71, "{top}");
        }
        assert_eq!(Tip::heaviest(false, false), 71);
        assert_eq!(Tip::heaviest(true, false), 131);
        assert_eq!(Tip::heaviest(false, true), 191);
        // Orders with a 168 kg top device.
        let all = orders();
        assert_eq!(all.len(), 24);
        for order in &all {
            assert_eq!(loads_safely(*order, 168, true), order[0] != 3, "{order:?}");
            assert_eq!(loads_safely(*order, 168, false), order[3] == 3, "{order:?}");
        }
        // The first goal, played.
        let goal = "alone=1&out=4&feet=0&top=71";
        let mut f = Tip::new(&fig("hall-tip"));
        assert!(f.readout().contains("4 bays loaded"));
        f.act(&press("empty"));
        f.act(&hit("bay:3"));
        f.act(&press("feet"));
        f.act(&hit("bay:3"));
        f.act(&set("top", 72.0));
        assert!(f.reached("stands=0") && !f.reached(goal));
        assert!(f.draw().contains("it tips"));
        f.act(&set("top", 71.0));
        assert!(f.reached(goal) && f.reached("stands=1"));
        // The second goal: top first tips, bottom up holds.
        let goal = "top=168&feetall=1&loadedin=4&tipped=0";
        let spec = fig("hall-tip").set("top", 168).set("empty", 1);
        let mut f = Tip::new(&spec);
        assert!(!f.reached(goal));
        for bay in [3, 0, 1, 2, 3] {
            f.act(&hit(&format!("bay:{bay}")));
        }
        assert!(f.reached("tipped=1") && !f.reached(goal));
        assert!(f.draw().contains("It tipped as bay 4 went in"));
        f.act(&press("empty"));
        for bay in [0, 3, 1, 2] {
            f.act(&hit(&format!("bay:{bay}")));
        }
        assert!(f.reached(goal));
        assert!(f.draw().contains("Loaded in the order 1, 4, 2, 3"));
        // Changing the top device's mass after loading wipes the log.
        f.act(&set("top", 40.0));
        f.act(&set("top", 168.0));
        assert!(!f.reached(goal));
        // Loading with the feet off does not count for the goal.
        let mut f = Tip::new(&spec);
        f.act(&press("feet"));
        for bay in [0, 1, 2, 3] {
            f.act(&hit(&format!("bay:{bay}")));
        }
        f.act(&press("feet"));
        assert!(f.reached("loadedin=4&tipped=0") && !f.reached(goal));
    }

    #[test]
    fn protectors_count_only_for_the_limit() {
        for att in 0..=30 {
            for cold in 0..=32 {
                let longest = Noise::longest(cold);
                for hot in 0..=32 {
                    let f = Noise { hot, cold, att };
                    assert_eq!(f.reached("longest=1"), hot == longest);
                    assert!(f.worn() <= f.bare() + 1e-9);
                }
            }
        }
        assert_eq!(Noise::longest(0), 5);
        let goal = "cold=0&longest=1";
        let mut f = Noise::new(&fig("hall-noise"));
        assert!(f.readout().contains("82.3 dB(A)"));
        f.act(&set("cold", 0.0));
        f.act(&set("hot", 1.5));
        assert!(!f.reached(goal));
        f.act(&set("hot", 1.25));
        assert!(f.reached(goal));
        f.act(&set("att", 30.0));
        assert!(f.reached(goal));
        // Eight hours in the hot aisle: both action values, within the
        // limit with 20 dB.
        let mut f = Noise {
            hot: 32,
            cold: 0,
            att: 20,
        };
        assert_eq!(tidy(f.bare(), 1), "88");
        assert_eq!(tidy(f.worn(), 1), "68");
        let drawn = f.draw();
        assert!(drawn.contains("At or above 85") && drawn.contains("Within the limit"));
        f.att = 0;
        assert!(f.draw().contains("Over the limit"));
        // Exactly 80 is at the lower action value, not below it.
        let f = Noise {
            hot: 0,
            cold: 32,
            att: 0,
        };
        assert_eq!(tidy(f.bare(), 6), "80");
        assert!(f.draw().contains("At or above 80"));
        assert!(f.readout().contains("at or above the lower action value"));
        let f = Noise {
            hot: 5,
            cold: 0,
            att: 0,
        };
        assert!(f.draw().contains("Below 80"));
    }

    #[test]
    fn the_room_follows_the_document() {
        assert_eq!(class(209), None);
        assert_eq!(class(208), Some(0));
        assert_eq!(class(170), Some(0));
        assert_eq!(class(169), Some(1));
        assert_eq!(class(150), Some(1));
        assert_eq!(class(149), Some(2));
        assert_eq!(class(130), Some(2));
        assert_eq!(class(129), Some(3));
        let goal = "leave=1&allowed=1";
        for o2 in 100..=209 {
            for inside in 0..=24 {
                for exam in [false, true] {
                    for alarm in [false, true] {
                        let f = Gas {
                            o2,
                            inside,
                            exam,
                            alarm,
                        };
                        let c = class(o2);
                        let may = match c {
                            None | Some(0) => true,
                            Some(1) => exam && inside < 16,
                            Some(2) => exam && inside < 8,
                            _ => false,
                        };
                        assert_eq!(f.reached(goal), alarm && may);
                        // Below 13.0% a person inside always reads leave.
                        assert_eq!(f.reached("leave=1"), alarm || o2 < 130);
                        if alarm || o2 < 130 {
                            assert!(f.headline().contains("leave the room at once"));
                        }
                        // Below 18% no unqualified green "met": the Dutch
                        // line shows, and any "met" is the German document's.
                        let drawn = f.draw();
                        let green = drawn.contains("lf-bold lf-good");
                        assert_eq!(green, !alarm && may && o2 >= 180, "{o2} {inside}");
                        assert_eq!(drawn.contains("Below 18%: in the NL"), o2 < 180);
                        if !alarm && may {
                            assert_eq!(
                                f.headline(),
                                if o2 < 180 {
                                    "The German document's conditions are met."
                                } else {
                                    "The document's conditions are met."
                                }
                            );
                        }
                    }
                }
            }
        }
        let mut f = Gas::new(&fig("hall-gas"));
        assert!(!f.reached(goal));
        assert!(f.readout().contains("15.5% oxygen (class 1)"));
        f.act(&press("alarm"));
        assert!(!f.reached(goal));
        f.act(&press("exam"));
        assert!(f.reached(goal));
        f.act(&set("o2", 12.0));
        assert!(!f.reached(goal));
        assert!(f.draw().contains("outside the document"));
        // At 10% with the switch off, the figure still says leave.
        let mut low = Gas::new(&fig("hall-gas").set("o2", 10));
        assert!(low.reached("leave=1") && !low.reached(goal));
        assert!(low.draw().contains("Alarm: sounding (low oxygen)"));
        assert!(low.readout().contains("alarm sounding"));
        low.act(&set("o2", 13.0));
        assert!(!low.reached("leave=1"));
        assert!(low.draw().contains("18: NL Arbobesluit 3.5g"));
        f.act(&set("o2", 20.9));
        assert_eq!(f.o2, 209);
        assert!(f.reached(goal));
    }

    #[test]
    fn every_figure_is_found() {
        for id in ["hall-loto", "hall-tip", "hall-noise", "hall-gas"] {
            assert!(figure(&fig(id)).is_some());
        }
        assert!(figure(&fig("cool-air")).is_none());
    }
}
