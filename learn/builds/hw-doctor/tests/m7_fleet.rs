//! Milestone 7: a whole fleet, and the report a technician works down.
//!
//! Run: `cargo test --test m7_fleet`

use std::cmp::Ordering;

use hwdoc::diagnose::{self, Diagnosis, Finding, Part, Problem};
use hwdoc::faults::{self, Fault};
use hwdoc::fleet::Fleet;
use hwdoc::report::{self, Action, Urgency};

#[test]
fn versions_compare_as_numbers() {
    use Ordering::*;
    let cases = [
        ("2.10.0", "2.9.4", Greater),
        ("5.9.3", "5.12.0", Less),
        ("22.39.1002", "22.41.1000", Less),
        // More digits is the larger number, not the smaller string.
        ("22.41.1000", "22.41.998", Greater),
        ("1.2", "1.2.0", Equal),
        ("1.2.1", "1.2", Greater),
        ("2.8.12", "2.8.12", Equal),
        ("1.0.0", "1.0.0-rc1", Less),
    ];
    for (a, b, want) in cases {
        assert_eq!(report::compare_versions(a, b), want, "{a} against {b}");
        assert_eq!(
            report::compare_versions(b, a),
            want.reverse(),
            "{b} against {a}"
        );
    }
}

#[test]
fn the_fleet_version_is_the_most_common_and_the_newest_on_a_tie() {
    assert_eq!(
        report::fleet_version(["2.9.4", "2.9.4", "2.10.0", "2.8.12"]),
        Some("2.9.4")
    );
    assert_eq!(report::fleet_version(["2.9.4", "2.10.0"]), Some("2.10.0"));
    assert_eq!(
        report::fleet_version(["5.12.0", "5.9.3", "5.9.3", "5.12.0"]),
        Some("5.12.0")
    );
    assert_eq!(report::fleet_version([]), None);
}

fn diagnosis(server: &str, findings: Vec<(Part, Problem)>, bios: &str) -> Diagnosis {
    Diagnosis {
        server: server.to_owned(),
        findings: findings
            .into_iter()
            .map(|(part, problem)| Finding {
                part,
                problem,
                evidence: Vec::new(),
            })
            .collect(),
        unreadable: Vec::new(),
        firmware: vec![
            ("BIOS".to_owned(), bios.to_owned()),
            ("BMC".to_owned(), "5.12.0".to_owned()),
        ],
    }
}

#[test]
fn actions_are_sorted_by_urgency_then_server_and_printed_one_a_line() {
    let ds = vec![
        diagnosis(
            "node09",
            vec![
                (Part::Drive("Bay 3".to_owned()), Problem::DriveWearing),
                (Part::Fan(4), Problem::FanStopped),
            ],
            "2.9.4",
        ),
        diagnosis("node02", vec![], "2.8.12"),
        diagnosis("node03", vec![], "2.10.0"),
        diagnosis(
            "node07",
            vec![
                (Part::Gpu("GPU3".to_owned()), Problem::OffTheBus),
                (Part::Psu(3), Problem::NoInput),
            ],
            "2.9.4",
        ),
        diagnosis(
            "node01",
            vec![
                (
                    Part::Dimm("CPU2_DIMM_C2".to_owned()),
                    Problem::CorrectableErrorsSpreading,
                ),
                (Part::Card("NIC2".to_owned()), Problem::NotSeated),
                (Part::Card("GPU1".to_owned()), Problem::RiserSuspect),
            ],
            "2.9.4",
        ),
        diagnosis(
            "node05",
            vec![(
                Part::Dimm("CPU1_DIMM_A1".to_owned()),
                Problem::UncorrectableErrors,
            )],
            "2.9.4",
        ),
    ];
    let r = report::report(&ds);
    let lines: Vec<String> = r.actions.iter().map(ToString::to_string).collect();
    assert_eq!(
        lines,
        [
            "[NOW] node05: replace DIMM in slot CPU1_DIMM_A1",
            "[NOW] node07: restore input to PSU3: check its feed, then the supply",
            "[NOW] node07: drain and return GPU in slot GPU3",
            "[NOW] node09: replace fan Fan4",
            "[SOON] node01: replace DIMM in slot CPU2_DIMM_C2",
            "[SOON] node01: swap the riser of slot GPU1",
            "[SOON] node01: reseat card in slot NIC2",
            "[SOON] node09: copy off and replace drive in Bay 3",
            "[PLAN] node02: update BIOS from 2.8.12 to 2.9.4",
        ]
    );
    assert_eq!(
        r.fleet_firmware,
        [
            ("BIOS".to_owned(), "2.9.4".to_owned()),
            ("BMC".to_owned(), "5.12.0".to_owned())
        ]
    );
    assert_eq!(
        r.to_string().lines().next(),
        Some("[NOW] node05: replace DIMM in slot CPU1_DIMM_A1")
    );
}

#[test]
fn an_action_prints_its_urgency_server_and_text() {
    let a = Action {
        urgency: Urgency::Plan,
        server: "node11".to_owned(),
        text: "update BMC from 5.9.3 to 5.12.0".to_owned(),
    };
    assert_eq!(
        a.to_string(),
        "[PLAN] node11: update BMC from 5.9.3 to 5.12.0"
    );
    assert!(Urgency::Now < Urgency::Soon && Urgency::Soon < Urgency::Plan);
}

#[test]
fn whole_fleets_are_found_with_no_one_accused() {
    for seed in 21..=40 {
        let fleet = Fleet::generate(seed);
        let ds: Vec<Diagnosis> = fleet.servers.iter().map(diagnose::diagnose).collect();
        let r = report::report(&ds);
        let score = faults::score(&fleet, &ds, &r);
        assert_eq!(
            (score.found, score.missed, score.false_accusations),
            (7, 0, 0),
            "seed {seed}:\n{r}"
        );
        assert_eq!(r.actions.len(), 7, "seed {seed}:\n{r}");
        assert_eq!(r, report::report_fleet(&fleet));
    }
}

#[test]
fn the_firmware_behind_is_reported_and_the_canary_is_not() {
    let fleet = Fleet::generate(3);
    let r = report::report_fleet(&fleet);
    let behind = fleet
        .planted()
        .iter()
        .find_map(|p| match &p.fault {
            Fault::FirmwareBehind { component, version } => {
                Some((p.server, component.clone(), version.clone()))
            }
            _ => None,
        })
        .unwrap();
    let updates: Vec<&Action> = r
        .actions
        .iter()
        .filter(|a| a.text.starts_with("update "))
        .collect();
    assert_eq!(updates.len(), 1);
    assert_eq!(updates[0].server, fleet.servers[behind.0].name);
    let fleet_version = &r
        .fleet_firmware
        .iter()
        .find(|(c, _)| *c == behind.1)
        .unwrap()
        .1;
    assert_eq!(
        updates[0].text,
        format!("update {} from {} to {fleet_version}", behind.1, behind.2)
    );
    assert_eq!(updates[0].urgency, Urgency::Plan);
    let bios = &r
        .fleet_firmware
        .iter()
        .find(|(c, _)| c == "BIOS")
        .unwrap()
        .1;
    assert_eq!(bios, "2.9.4", "the canary's 2.10.0 is one server's");
}

#[test]
fn the_report_lists_what_could_not_be_read() {
    let mut fleet = Fleet::healthy(2);
    fleet.servers[4].nvme[0].page.truncate(100);
    let ds: Vec<Diagnosis> = fleet.servers.iter().map(diagnose::diagnose).collect();
    let r = report::report(&ds);
    assert!(
        r.unreadable
            .iter()
            .any(|(s, what)| s == "node05" && what.contains("Bay 1"))
    );
    assert!(r.to_string().contains("[UNREAD] node05: Bay 1"));
}
