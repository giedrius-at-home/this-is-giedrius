//! Milestone 5: a Redfish client that follows links.
//!
//! Run: `cargo test --test m5_redfish`

mod common;

use hwdoc::faults::Fault;
use hwdoc::fleet::{Fleet, Tree};
use hwdoc::json::{self, Value};
use hwdoc::redfish;
use hwdoc::transport::{Response, Transport, TransportError};

fn link(path: &str) -> Value {
    json::object([("@odata.id", Value::from(path))])
}

fn resource(path: &str, kind: &str, rest: Vec<(&str, Value)>) -> Value {
    let mut members = vec![
        ("@odata.id", Value::from(path)),
        ("@odata.type", Value::from(kind)),
    ];
    members.extend(rest);
    json::object(members)
}

#[test]
fn links_are_every_odata_id_but_its_own() {
    let body = resource(
        "/redfish/v1/Chassis/1",
        "#Chassis.v1_29_0.Chassis",
        vec![
            ("Thermal", link("/redfish/v1/Chassis/1/Thermal")),
            (
                "Links",
                json::object([(
                    "ComputerSystems",
                    Value::Array(vec![
                        link("/redfish/v1/Systems/1"),
                        link("/redfish/v1/Systems/1"),
                    ]),
                )]),
            ),
            (
                "Power",
                link("/redfish/v1/Chassis/1/Power#/PowerSupplies/0"),
            ),
            ("Elsewhere", link("https://example.invalid/x")),
            ("Self", link("/redfish/v1/Chassis/1")),
        ],
    );
    assert_eq!(
        redfish::links(&body),
        [
            "/redfish/v1/Chassis/1/Thermal",
            "/redfish/v1/Systems/1",
            "/redfish/v1/Chassis/1/Power"
        ]
    );
}

#[test]
fn the_crawl_reads_every_resource_once() {
    let fleet = Fleet::generate(1);
    for s in fleet.servers.iter().take(4) {
        let tree = &s.redfish;
        tree.reset_counts();
        let mut t = tree;
        let crawl = redfish::crawl(&mut t).unwrap();
        assert!(crawl.failed.is_empty(), "{:?}", crawl.failed);
        assert_eq!(crawl.resources.len(), tree.paths().len());
        assert_eq!(tree.served_total() as usize, tree.paths().len());
        assert!(tree.served_twice().is_empty());
        assert_eq!(tree.served(redfish::ROOT), 1);
    }
}

/// A service whose paths are not the ones a client would guess.
fn odd_tree() -> Tree {
    let mut tree = Tree::new();
    tree.insert(
        "/redfish/v1/",
        &resource(
            "/redfish/v1/",
            "#ServiceRoot.v1_22_0.ServiceRoot",
            vec![
                ("Systems", link("/redfish/v1/Systems")),
                ("Chassis", link("/redfish/v1/Chassis")),
            ],
        ),
    );
    tree.insert(
        "/redfish/v1/Systems",
        &resource(
            "/redfish/v1/Systems",
            "#ComputerSystemCollection.ComputerSystemCollection",
            vec![(
                "Members",
                Value::Array(vec![link("/redfish/v1/Systems/Self-1")]),
            )],
        ),
    );
    tree.insert(
        "/redfish/v1/Systems/Self-1",
        &resource(
            "/redfish/v1/Systems/Self-1",
            "#ComputerSystem.v1_29_0.ComputerSystem",
            vec![
                ("Memory", link("/redfish/v1/Systems/Self-1/Mem")),
                (
                    "Links",
                    json::object([(
                        "Chassis",
                        Value::Array(vec![link("/redfish/v1/Chassis/Board")]),
                    )]),
                ),
                (
                    "Status",
                    json::object([
                        ("Health", Value::from("OK")),
                        ("HealthRollup", Value::from("Critical")),
                    ]),
                ),
            ],
        ),
    );
    tree.insert(
        "/redfish/v1/Systems/Self-1/Mem",
        &resource(
            "/redfish/v1/Systems/Self-1/Mem",
            "#MemoryCollection.MemoryCollection",
            vec![(
                "Members",
                Value::Array(vec![
                    link("/redfish/v1/Systems/Self-1/Mem/d0"),
                    link("/redfish/v1/Systems/Self-1/Mem/gone"),
                    link("/redfish/v1/Systems/Self-1/Mem/d1"),
                ]),
            )],
        ),
    );
    for (id, label, health) in [("d0", "P1-DIMMA1", "OK"), ("d1", "P1-DIMMB1", "Critical")] {
        let path = format!("/redfish/v1/Systems/Self-1/Mem/{id}");
        tree.insert(
            &path,
            &resource(
                &path,
                "#Memory.v1_24_0.Memory",
                vec![
                    ("Id", Value::from(id)),
                    ("DeviceLocator", Value::from("wrong, deprecated")),
                    (
                        "Location",
                        json::object([(
                            "PartLocation",
                            json::object([("ServiceLabel", Value::from(label))]),
                        )]),
                    ),
                    (
                        "Status",
                        json::object([
                            ("State", Value::from("Enabled")),
                            ("Health", Value::from(health)),
                        ]),
                    ),
                ],
            ),
        );
    }
    tree.insert(
        "/redfish/v1/Chassis",
        &resource(
            "/redfish/v1/Chassis",
            "#ChassisCollection.ChassisCollection",
            vec![(
                "Members",
                Value::Array(vec![link("/redfish/v1/Chassis/Board")]),
            )],
        ),
    );
    tree.insert(
        "/redfish/v1/Chassis/Board",
        &resource(
            "/redfish/v1/Chassis/Board",
            "#Chassis.v1_29_0.Chassis",
            vec![
                (
                    "Power",
                    link("/redfish/v1/Chassis/Board/Power#/PowerSupplies/0"),
                ),
                ("Broken", link("/redfish/v1/Chassis/Board/Broken")),
                (
                    "Drives",
                    Value::Array(vec![link("/redfish/v1/Chassis/Board/Drives/0")]),
                ),
                (
                    "Status",
                    json::object([
                        ("Health", Value::from("OK")),
                        ("HealthRollup", Value::from("Critical")),
                    ]),
                ),
            ],
        ),
    );
    tree.insert(
        "/redfish/v1/Chassis/Board/Power",
        &resource(
            "/redfish/v1/Chassis/Board/Power",
            "#Power.v1_7_3.Power",
            vec![],
        ),
    );
    tree.insert_text("/redfish/v1/Chassis/Board/Broken", "{\"@odata.id\": ");
    tree.insert(
        "/redfish/v1/Chassis/Board/Drives/0",
        &resource(
            "/redfish/v1/Chassis/Board/Drives/0",
            "#Drive.v1_22_0.Drive",
            vec![
                ("Id", Value::from("0")),
                (
                    "PhysicalLocation",
                    json::object([(
                        "PartLocation",
                        json::object([("ServiceLabel", Value::from("Front bay 0"))]),
                    )]),
                ),
                (
                    "Status",
                    json::object([
                        ("State", Value::from("Enabled")),
                        ("Health", Value::from("Warning")),
                    ]),
                ),
            ],
        ),
    );
    tree
}

#[test]
fn the_crawl_follows_links_it_did_not_guess() {
    let tree = odd_tree();
    let mut t = &tree;
    let crawl = redfish::crawl(&mut t).unwrap();
    let memory = crawl.components("Memory");
    assert_eq!(memory.len(), 2);
    assert_eq!(
        memory[1].label, "P1-DIMMB1",
        "the ServiceLabel, not the Id or the deprecated DeviceLocator"
    );
    assert_eq!(memory[1].health.as_deref(), Some("Critical"));
    assert_eq!(memory[1].state.as_deref(), Some("Enabled"));
    let drives = crawl.components("Drive");
    assert_eq!(drives[0].label, "Front bay 0");
    assert_eq!(drives[0].id, "0");
}

#[test]
fn a_fragment_is_a_part_of_a_resource() {
    let tree = odd_tree();
    let mut t = &tree;
    redfish::crawl(&mut t).unwrap();
    assert_eq!(tree.served("/redfish/v1/Chassis/Board/Power"), 1);
    assert_eq!(
        tree.served("/redfish/v1/Chassis/Board/Power#/PowerSupplies/0"),
        0
    );
    assert!(tree.served_twice().is_empty());
}

#[test]
fn a_missing_or_broken_resource_does_not_end_the_crawl() {
    let tree = odd_tree();
    let mut t = &tree;
    let crawl = redfish::crawl(&mut t).unwrap();
    let failed: Vec<&str> = crawl.failed.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(failed.len(), 2);
    assert!(failed.contains(&"/redfish/v1/Systems/Self-1/Mem/gone"));
    assert!(failed.contains(&"/redfish/v1/Chassis/Board/Broken"));
    assert!(
        crawl
            .resources
            .contains_key("/redfish/v1/Systems/Self-1/Mem/d1")
    );
    assert!(
        crawl
            .resources
            .contains_key("/redfish/v1/Chassis/Board/Drives/0")
    );
    assert_eq!(crawl.resources.len(), tree.paths().len() - 1);
}

#[test]
fn health_is_the_parts_own_not_its_rollup() {
    let tree = odd_tree();
    let mut t = &tree;
    let crawl = redfish::crawl(&mut t).unwrap();
    let chassis = crawl.components("Chassis");
    assert_eq!(chassis[0].health.as_deref(), Some("OK"));
    let systems = crawl.components("ComputerSystem");
    assert_eq!(systems[0].health.as_deref(), Some("OK"));
    let unhealthy: usize = ["ComputerSystem", "Chassis", "Memory", "Drive"]
        .iter()
        .map(|k| {
            crawl
                .components(k)
                .iter()
                .filter(|c| c.health.as_deref().is_some_and(|h| h != "OK"))
                .count()
        })
        .sum();
    assert_eq!(unhealthy, 2, "one DIMM and one drive, each counted once");
    let all: Vec<String> = crawl.unhealthy().into_iter().map(|c| c.label).collect();
    assert_eq!(all, ["Front bay 0", "P1-DIMMB1"], "in path order");
}

/// A root with one collection of `members`, given whole.
fn small_tree(members: Vec<Value>) -> Tree {
    let mut tree = Tree::new();
    tree.insert(
        "/redfish/v1/",
        &resource(
            "/redfish/v1/",
            "#ServiceRoot.v1_22_0.ServiceRoot",
            vec![("Things", link("/redfish/v1/Things"))],
        ),
    );
    tree.insert(
        "/redfish/v1/Things",
        &resource(
            "/redfish/v1/Things",
            "#ProcessorCollection.ProcessorCollection",
            vec![("Members", Value::Array(members))],
        ),
    );
    tree
}

#[test]
fn unhealthy_is_any_schemas_own_health_and_never_a_rollup() {
    let status = |pairs: Vec<(&str, &str)>| {
        json::object(
            pairs
                .into_iter()
                .map(|(k, v)| (k, Value::from(v)))
                .collect::<Vec<_>>(),
        )
    };
    let mut tree = small_tree(vec![
        link("/redfish/v1/Things/cpu0"),
        link("/redfish/v1/Things/rollup"),
    ]);
    tree.insert(
        "/redfish/v1/Things/cpu0",
        &resource(
            "/redfish/v1/Things/cpu0",
            "#Processor.v1_22_0.Processor",
            vec![
                ("Id", Value::from("cpu0")),
                ("Status", status(vec![("Health", "Critical")])),
            ],
        ),
    );
    tree.insert(
        "/redfish/v1/Things/rollup",
        &resource(
            "/redfish/v1/Things/rollup",
            "#Chassis.v1_29_0.Chassis",
            vec![
                ("Id", Value::from("rollup")),
                ("Status", status(vec![("HealthRollup", "Critical")])),
            ],
        ),
    );
    let mut t = &tree;
    let crawl = redfish::crawl(&mut t).unwrap();
    let ids: Vec<String> = crawl.unhealthy().into_iter().map(|c| c.id).collect();
    assert_eq!(
        ids,
        ["cpu0"],
        "a Processor is a part too; a rollup alone is not health"
    );
}

#[test]
fn a_member_with_more_than_its_odata_id_is_followed() {
    let member = json::object([
        ("@odata.id", Value::from("/redfish/v1/Things/1")),
        ("Name", Value::from("the first")),
    ]);
    let mut tree = small_tree(vec![member]);
    tree.insert(
        "/redfish/v1/Things/1",
        &resource(
            "/redfish/v1/Things/1",
            "#Processor.v1_22_0.Processor",
            vec![("Up", link("/redfish/v1"))],
        ),
    );
    let mut t = &tree;
    let crawl = redfish::crawl(&mut t).unwrap();
    assert!(crawl.resources.contains_key("/redfish/v1/Things/1"));
    // "/redfish/v1" is the root (DSP0266 Table 5): read once, not failed.
    assert!(crawl.failed.is_empty(), "{:?}", crawl.failed);
    assert_eq!(tree.served("/redfish/v1/"), 1);
    assert_eq!(tree.served("/redfish/v1"), 0);
}

#[test]
fn a_paged_collection_is_read_to_its_last_page() {
    // DSP0266 7.2.2: each page but the last carries Members@odata.nextLink,
    // a URI string; its value is opaque.
    // Every page answers with the collection's own @odata.id.
    let page = |members: Vec<Value>, next: Option<&str>| {
        let mut rest = vec![
            ("Members@odata.count", Value::Int(5)),
            ("Members", Value::Array(members)),
        ];
        if let Some(n) = next {
            rest.push(("Members@odata.nextLink", Value::from(n)));
        }
        resource(
            "/redfish/v1/Things",
            "#ProcessorCollection.ProcessorCollection",
            rest,
        )
    };
    let member = |i: u32| link(&format!("/redfish/v1/Things/{i}"));
    let mut tree = small_tree(Vec::new());
    tree.insert(
        "/redfish/v1/Things",
        &page(
            vec![member(0), member(1)],
            Some("/redfish/v1/Things?$skiptoken=x7"),
        ),
    );
    tree.insert(
        "/redfish/v1/Things?$skiptoken=x7",
        &page(
            vec![member(2), member(3)],
            Some("/redfish/v1/Things?$skiptoken=q2"),
        ),
    );
    tree.insert(
        "/redfish/v1/Things?$skiptoken=q2",
        &page(vec![member(4)], None),
    );
    for i in 0..5 {
        let path = format!("/redfish/v1/Things/{i}");
        tree.insert(
            &path,
            &resource(&path, "#Processor.v1_22_0.Processor", vec![]),
        );
    }
    let mut t = &tree;
    let crawl = redfish::crawl(&mut t).unwrap();
    assert!(crawl.failed.is_empty(), "{:?}", crawl.failed);
    assert_eq!(crawl.of_kind("Processor").len(), 5);
    assert_eq!(tree.served("/redfish/v1/Things?$skiptoken=q2"), 1);
    assert!(tree.served_twice().is_empty());
}

#[test]
fn the_log_services_are_followed() {
    // The first server whose event log fills more than one page of the
    // SEL collection: each page but the last links the next.
    let server = (1..=20)
        .flat_map(|seed| Fleet::generate(seed).servers)
        .find(|s| s.sel.len() / 16 > hwdoc::fleet::SEL_PAGE)
        .expect("a server with a paged event log");
    let tree = &server.redfish;
    assert!(tree.paths().iter().any(|p| p.contains("?$skip=")));
    let mut t = tree;
    let crawl = redfish::crawl(&mut t).unwrap();
    let entries = crawl.of_kind("LogEntry");
    assert_eq!(
        entries.len(),
        server.sel.len() / 16,
        "one entry for each SEL record"
    );
    assert_eq!(
        tree.served("/redfish/v1/Managers/bmc/LogServices/SEL/Entries"),
        1
    );
}

#[test]
fn schemas_and_their_versions() {
    assert_eq!(
        redfish::schema("#Memory.v1_24_0.Memory"),
        Some(("Memory".to_owned(), Some((1, 24, 0))))
    );
    assert_eq!(
        redfish::schema("#MemoryCollection.MemoryCollection"),
        Some(("MemoryCollection".to_owned(), None))
    );
    assert_eq!(redfish::schema("Memory"), None);
    let (_, old) = redfish::schema("#LogService.v1_9_0.LogService").unwrap();
    let (_, new) = redfish::schema("#LogEntry.v1_22_0.LogEntry").unwrap();
    assert!(old < new);
}

struct Refusing;

impl Transport for Refusing {
    fn get(&mut self, _: &str) -> Result<Response, TransportError> {
        Ok(Response {
            status: 401,
            body: String::new(),
        })
    }
}

struct Dead;

impl Transport for Dead {
    fn get(&mut self, _: &str) -> Result<Response, TransportError> {
        Err(TransportError::Timeout)
    }
}

#[test]
fn a_refused_or_dead_service_ends_the_crawl() {
    assert!(matches!(
        redfish::crawl(&mut Refusing),
        Err(TransportError::Unauthorized)
    ));
    assert!(matches!(
        redfish::crawl(&mut Dead),
        Err(TransportError::Timeout)
    ));
}

#[test]
fn the_model_tree_shows_its_planted_faults() {
    let (fleet, server, fault) =
        common::find_fault(1..50, |f| matches!(f, Fault::PsuNoInput { .. })).unwrap();
    let Fault::PsuNoInput { psu } = fault else {
        unreachable!()
    };
    let mut t = &fleet.servers[server].redfish;
    let crawl = redfish::crawl(&mut t).unwrap();
    let inputs = crawl.power_inputs();
    assert_eq!(inputs.len(), 4);
    for (id, input) in inputs {
        let expected = if id == format!("PSU{psu}") {
            "LossOfInput"
        } else {
            "Normal"
        };
        assert_eq!(input.as_deref(), Some(expected));
    }
    let firmware = crawl.firmware();
    let ids: Vec<&str> = firmware.iter().map(|(i, _)| i.as_str()).collect();
    assert_eq!(ids, ["BIOS", "BMC", "NIC", "NVMe"]);
    assert_eq!(crawl.components("Memory").len(), 48);
    assert_eq!(crawl.components("Fan").len(), 6);
    assert_eq!(crawl.components("PCIeDevice").len(), 12);
}
