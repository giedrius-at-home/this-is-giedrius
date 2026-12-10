//! GIVEN: the program that takes the build's measurements, prints a
//! fleet's report, and decodes your own machine's files. You do not write
//! this file; it calls the modules you do.
//!
//! ```text
//! cargo run --release -- measure          the three measurements
//! cargo run --release -- measure decode   decoding rate (milestones 1 to 3)
//! cargo run --release -- measure requests GETs of a crawl (milestone 5)
//! cargo run --release -- measure found    faults found and accused (7)
//! cargo run --release -- report SEED      the report for fleet SEED
//! cargo run --release -- smbios EP TABLE  decode an entry point and table
//! cargo run --release -- nvme PAGE        decode a saved SMART log page
//! cargo run --release -- links            this machine's PCIe links
//! ```

use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

use hwdoc::diagnose::{self, Diagnosis, Finding, Part, Problem};
use hwdoc::faults::{self, Score};
use hwdoc::fleet::{Fleet, PcieDevice, Tree};
use hwdoc::ipmi::{self, Level, SelRecord};
use hwdoc::kernel;
use hwdoc::model;
use hwdoc::nvme;
use hwdoc::redfish;
use hwdoc::report::{self, Action, Report, Urgency};
use hwdoc::smbios;
use hwdoc::transport::Transport;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |i: usize| args.get(i).map(String::as_str);
    let result = match arg(0) {
        Some("measure") => match arg(1) {
            None => {
                measure_decode();
                measure_requests();
                measure_found();
                Ok(())
            }
            Some("decode") => {
                measure_decode();
                Ok(())
            }
            Some("requests") => {
                measure_requests();
                Ok(())
            }
            Some("found") => {
                measure_found();
                Ok(())
            }
            Some(other) => Err(format!(
                "no measurement {other:?}: decode, requests or found"
            )),
        },
        Some("report") => {
            let seed = arg(1).and_then(|s| s.parse().ok()).unwrap_or(1);
            print!("{}", report::report_fleet(&Fleet::generate(seed)));
            Ok(())
        }
        Some("smbios") => match (arg(1), arg(2)) {
            (Some(ep), Some(table)) => local_smbios(ep, table),
            _ => Err("usage: hwdoc smbios ENTRY_POINT TABLE".to_owned()),
        },
        Some("nvme") => match arg(1) {
            Some(page) => local_nvme(page),
            None => Err("usage: hwdoc nvme PAGE".to_owned()),
        },
        Some("links") => local_links(),
        _ => Err(
            "usage: hwdoc measure [decode|requests|found] | report SEED | smbios EP TABLE | nvme PAGE | links".to_owned(),
        ),
    };
    if let Err(e) = result {
        eprintln!("{e}");
        std::process::exit(2);
    }
}

// ----------------------------------------------------------------------
// The measurements.

const SEEDS: u64 = 100;

// Each measurement needs only its own milestones: `decode` milestones 1
// to 3, `requests` 5, `found` all of 1 to 7.

fn measure_requests() {
    // Requests: your crawl against one that keeps no list of what it has
    // read, only of the path it took to get there.
    let fleet = Fleet::generate(1);
    let tree = &fleet.servers[0].redfish;
    tree.reset_counts();
    let mut t = tree;
    let crawl = redfish::crawl(&mut t).expect("the model tree is served");
    let yours = tree.served_total();
    tree.reset_counts();
    let mut path = Vec::new();
    naive_crawl(tree, redfish::ROOT, &mut path);
    let naive = tree.served_total();
    println!(
        "requests for one server's tree ({} resources): yours {yours}, a crawl without a list of what it read {naive}",
        crawl.resources.len()
    );
}

fn measure_found() {
    // Findings over 100 fleets: your rules against naive ones.
    let mut mine = Score::default();
    let mut theirs = Score::default();
    for seed in 1..=SEEDS {
        let fleet = Fleet::generate(seed);
        let diagnoses: Vec<Diagnosis> = fleet.servers.iter().map(diagnose::diagnose).collect();
        let report = report::report(&diagnoses);
        mine += faults::score(&fleet, &diagnoses, &report);
        let (naive_d, naive_r) = naive_fleet(&fleet);
        theirs += faults::score(&fleet, &naive_d, &naive_r);
    }
    let planted = SEEDS * 7;
    println!(
        "over {SEEDS} fleets, {planted} planted faults: yours found {}, missed {}, accused {} healthy; naive rules found {}, missed {}, accused {} healthy",
        mine.found,
        mine.missed,
        mine.false_accusations,
        theirs.found,
        theirs.missed,
        theirs.false_accusations
    );
}

fn measure_decode() {
    // Decoding speed: SMBIOS structures, SDR sensors, SEL records and
    // NVMe pages, over a whole fleet, repeated.
    let fleet = Fleet::generate(2);
    let start = Instant::now();
    let mut records = 0u64;
    let mut rounds = 0;
    while rounds < 3 || start.elapsed().as_secs_f64() < 1.0 {
        for s in &fleet.servers {
            let table = smbios::structures(&s.dmi_table).expect("model table");
            records += table.len() as u64;
            records += ipmi::parse_sdr(&s.sdr).expect("model SDR").len() as u64;
            records += ipmi::parse_sel(&s.sel).expect("model SEL").len() as u64;
            for d in &s.nvme {
                nvme::parse(&d.page).expect("model page");
                records += 1;
            }
        }
        rounds += 1;
    }
    let rate = records as f64 / start.elapsed().as_secs_f64();
    println!("decoded {records} records in {rounds} rounds: {rate:.0} records a second");
}

fn naive_crawl(tree: &Tree, path: &str, on_path: &mut Vec<String>) {
    if on_path.iter().any(|p| p == path) {
        return;
    }
    let mut t = tree;
    let Ok(response) = t.get(path) else { return };
    let Ok(body) = hwdoc::json::parse(&response.body) else {
        return;
    };
    on_path.push(path.to_owned());
    for link in redfish::links(&body) {
        naive_crawl(tree, &link, on_path);
    }
    on_path.pop();
}

/// Rules that fire on anything: any memory error by its label, any fan
/// not plainly fine, any loss of input ever logged, any drive count above
/// zero, any Xid, any link below its maximum, any firmware not the most
/// common.
fn naive_fleet(fleet: &Fleet) -> (Vec<Diagnosis>, Report) {
    let mut diagnoses = Vec::new();
    for s in &fleet.servers {
        let mut parts: BTreeSet<Part> = BTreeSet::new();
        for e in kernel::edac_errors(&s.kernel_log) {
            parts.insert(Part::Dimm(e.label));
        }
        let sensors = ipmi::parse_sdr(&s.sdr).unwrap_or_default();
        for sensor in sensors.iter().filter(|x| x.sensor_type == 0x04) {
            let fan = sensor.number - model::fan_sensor(0);
            match s.readings.iter().find(|(n, _)| *n == sensor.number) {
                Some((_, Some(raw))) if sensor.level(*raw) == Level::Ok => {}
                _ => {
                    parts.insert(Part::Fan(fan));
                }
            }
        }
        for r in ipmi::parse_sel(&s.sel).unwrap_or_default() {
            if let SelRecord::System(e) = r
                && e.description() == Some("Power Supply AC lost")
            {
                parts.insert(Part::Psu(e.sensor - model::psu_sensor(0)));
            }
        }
        for d in &s.nvme {
            if let Ok(log) = nvme::parse(&d.page)
                && (log.critical_warning != 0 || log.media_errors > 0 || log.error_log_entries > 0)
                && let Some(slot) = model::slot_at(&d.address)
            {
                parts.insert(Part::Drive(slot.label.to_owned()));
            }
        }
        for x in kernel::xids(&s.kernel_log) {
            if let Some(slot) = model::slot_at(&x.address) {
                parts.insert(Part::Gpu(slot.label.to_owned()));
            }
        }
        for slot in model::SLOTS
            .iter()
            .filter(|x| x.kind == model::CardKind::Gpu)
        {
            if !s.pcie.iter().any(|d| d.address == slot.address) {
                parts.insert(Part::Gpu(slot.label.to_owned()));
            }
        }
        for d in &s.pcie {
            if let Some(link) = kernel::link(d)
                && link.degraded(false)
                && let Some(slot) = model::slot_at(&d.address)
            {
                parts.insert(Part::Card(slot.label.to_owned()));
            }
        }
        let mut t = &s.redfish;
        let crawl = redfish::crawl(&mut t).unwrap_or_default();
        diagnoses.push(Diagnosis {
            server: s.name.clone(),
            findings: parts
                .into_iter()
                .map(|part| Finding {
                    part,
                    problem: Problem::NotSeated,
                    evidence: Vec::new(),
                })
                .collect(),
            unreadable: Vec::new(),
            firmware: crawl.firmware(),
        });
    }
    let mut report = Report::default();
    let mut counts: BTreeMap<(String, String), usize> = BTreeMap::new();
    for d in &diagnoses {
        for (c, v) in &d.firmware {
            *counts.entry((c.clone(), v.clone())).or_default() += 1;
        }
    }
    for d in &diagnoses {
        for (c, v) in &d.firmware {
            let common = counts
                .iter()
                .filter(|((k, _), _)| k == c)
                .max_by_key(|(_, n)| **n)
                .map(|((_, v), _)| v.clone())
                .unwrap_or_default();
            if *v != common {
                report.actions.push(Action {
                    urgency: Urgency::Plan,
                    server: d.server.clone(),
                    text: format!("update {c} from {v} to {common}"),
                });
            }
        }
    }
    (diagnoses, report)
}

// ----------------------------------------------------------------------
// Your own machine. Reading the DMI table and an NVMe log page needs
// root; save them as files first (the README says how), then decode the
// files here as yourself.

fn read(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{path}: {e}"))
}

fn local_smbios(ep: &str, table: &str) -> Result<(), String> {
    let inv = smbios::decode(&read(ep)?, &read(table)?).map_err(|e| e.to_string())?;
    println!(
        "SMBIOS {}.{}.{}",
        inv.entry.major, inv.entry.minor, inv.entry.docrev
    );
    if let Some(f) = &inv.firmware {
        println!(
            "firmware: {:?} {:?} {:?}",
            f.vendor, f.version, f.release_date
        );
    }
    if let Some(s) = &inv.system {
        println!("system: {:?} {:?}", s.manufacturer, s.product);
    }
    for p in &inv.processors {
        println!(
            "processor {:?}: {:?}, {:?} cores, {:?} threads, max {} MHz",
            p.socket, p.version, p.cores, p.threads, p.max_speed_mhz
        );
    }
    for m in &inv.memory {
        println!(
            "memory {:?} ({:?}): {:?}, {:?} MT/s, part {:?}",
            m.device_locator, m.bank_locator, m.size, m.speed_mts, m.part_number
        );
    }
    Ok(())
}

fn local_nvme(page: &str) -> Result<(), String> {
    let log = nvme::parse(&read(page)?).map_err(|e| e.to_string())?;
    println!(
        "{} degrees C, spare {}% (threshold {}%), {}% used, warnings {:?}",
        log.temperature_celsius(),
        log.available_spare,
        log.spare_threshold,
        log.percentage_used,
        log.warnings()
    );
    println!(
        "written {} bytes, {} power-on hours, {} unsafe shutdowns, {} media errors, {} error log entries",
        log.bytes_written(),
        log.power_on_hours,
        log.unsafe_shutdowns,
        log.media_errors,
        log.error_log_entries
    );
    Ok(())
}

fn local_links() -> Result<(), String> {
    let root = "/sys/bus/pci/devices";
    let mut entries: Vec<_> = std::fs::read_dir(root)
        .map_err(|e| format!("{root}: {e}"))?
        .filter_map(Result::ok)
        .collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let address = entry.file_name().to_string_lossy().into_owned();
        let mut files = Vec::new();
        for name in [
            "current_link_speed",
            "current_link_width",
            "max_link_speed",
            "max_link_width",
            "aer_dev_correctable",
        ] {
            if let Ok(text) = std::fs::read_to_string(entry.path().join(name)) {
                files.push((name.to_owned(), text));
            }
        }
        let device = PcieDevice { address, files };
        if let Some(link) = kernel::link(&device) {
            println!(
                "{}: x{} of x{}, {:?} of {:?} tenths of GT/s, {} corrected errors",
                device.address,
                link.width,
                link.max_width,
                link.speed,
                link.max_speed,
                link.aer_total
            );
        }
    }
    Ok(())
}
