//! GIVEN: a simulated fleet of model servers. You do not write this module.
//!
//! [`Fleet::generate`] builds, from a seed, 24 servers of the model in
//! `model.rs` (`node01` to `node24`), and the fault planter
//! (`faults.rs`) breaks seven parts somewhere in it. Each [`Server`] is
//! what you could collect from a real one, in the formats the real one
//! uses, and nothing more:
//!
//! - `smbios_entry_point` and `dmi_table`: the files
//!   `/sys/firmware/dmi/tables/smbios_entry_point` and `.../DMI`, the
//!   SMBIOS 3 entry point and structure table, laid out as DMTF's DSP0134
//!   3.10.0 says (types 0, 1, 4, 16, 17, 19 and 127);
//! - `sdr` and `readings`: the BMC's sensor data record repository (full
//!   sensor records and one management controller locator record) and
//!   the raw byte each sensor reads now (`None` when the BMC could not
//!   read it), as ipmitool 1.8.19 lays them out;
//! - `sel`: the BMC's system event log, 16-byte records;
//! - `kernel_log`: the kernel's ring buffer as `dmesg` prints it, with
//!   EDAC lines in the shape `drivers/edac/edac_mc.c` prints at Linux
//!   v7.0, machine-check summaries as `arch/x86/kernel/cpu/mce/core.c`
//!   prints them, and NVIDIA's Xid lines (the address bare on half the
//!   servers, after `PCI:` on the other half). A corrected memory error shows
//!   as both an EDAC line and a machine check here, to teach the two side
//!   by side; a real kernel prints the machine check of an error that
//!   EDAC or its corrected-error collector has handled only when booted
//!   with `mce=print_all`;
//! - `pcie`: for each PCIe device, the sysfs files `current_link_speed`,
//!   `current_link_width`, `max_link_speed`, `max_link_width` and
//!   `aer_dev_correctable`, as Linux v7.0 writes them;
//! - `nvme`: each drive's SMART / Health Information log page (log
//!   identifier 02h), 512 bytes, as `nvme get-log --log-id=2
//!   --log-len=512 --raw-binary` would save it;
//! - `nvidia_smi`: an excerpt in the shape of `nvidia-smi -q`;
//! - `redfish`: the BMC's Redfish tree, every `@odata.type` at the newest
//!   version in DMTF's schema bundle 2026.2, served through [`Transport`].
//!
//! Healthy servers are not spotless, because real ones are not: a few
//! correctable memory errors, a weak memory cell whose errors all fall in
//! one page, a hot day in the hall, a reading the BMC missed, a supply
//! that lost its input for a few seconds, failed commands in a drive's
//! error log, an idle GPU whose link has dropped to 2.5 GT/s, an Xid that
//! only killed an application, a labels file that names the wrong DIMM.
//! A rule that fires on any of these accuses a healthy server.
//!
//! Every number, name, version and line here is the model's. The
//! encoders below are written from the same documents your decoders are;
//! reading them is allowed, but the specification is the better teacher.

use std::collections::BTreeMap;
use std::sync::Mutex;

use crate::faults::{self, Planted};
use crate::json::{self, Value};
use crate::model::{self, CardKind};
use crate::rng::Rng;
use crate::transport::{Response, Transport, TransportError};

/// Servers in a fleet.
pub const SERVERS: usize = 24;

/// The firmware the fleet runs: BIOS, BMC, NIC, NVMe (the model's).
pub const FLEET_FIRMWARE: [&str; 4] = ["2.9.4", "5.12.0", "22.41.1000", "1.3.0"];

/// One PCIe device's sysfs files, under `/sys/bus/pci/devices/<address>/`.
#[derive(Clone, Debug)]
pub struct PcieDevice {
    pub address: String,
    /// File name and contents, each ending in a newline as sysfs gives it.
    pub files: Vec<(String, String)>,
}

impl PcieDevice {
    /// The contents of the file `name`, if the device has it.
    pub fn file(&self, name: &str) -> Option<&str> {
        self.files
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, text)| text.as_str())
    }
}

/// One NVMe drive's SMART / Health Information log page.
#[derive(Clone, Debug)]
pub struct NvmeLog {
    /// The kernel's name for the controller, such as `nvme2`.
    pub device: String,
    /// Its PCI address, which `model::slot_at` turns into a bay.
    pub address: String,
    /// The 512 bytes of log page 02h.
    pub page: Vec<u8>,
}

/// Everything collected from one server.
#[derive(Clone, Debug)]
pub struct Server {
    pub name: String,
    pub smbios_entry_point: Vec<u8>,
    pub dmi_table: Vec<u8>,
    pub sdr: Vec<u8>,
    /// Each sensor's number and its raw reading now.
    pub readings: Vec<(u8, Option<u8>)>,
    pub sel: Vec<u8>,
    pub kernel_log: String,
    pub pcie: Vec<PcieDevice>,
    pub nvme: Vec<NvmeLog>,
    pub nvidia_smi: String,
    pub redfish: Tree,
}

/// A Redfish service's resources by path, served from memory. It counts
/// every GET it answers, so that a test can ask the service, not the
/// client, how many requests were made.
#[derive(Debug, Default)]
pub struct Tree {
    resources: BTreeMap<String, String>,
    served: Mutex<BTreeMap<String, u32>>,
}

impl Clone for Tree {
    /// A copy of the resources, with its counts at zero.
    fn clone(&self) -> Tree {
        Tree {
            resources: self.resources.clone(),
            served: Mutex::default(),
        }
    }
}

impl Tree {
    pub fn new() -> Tree {
        Tree::default()
    }

    /// Adds (or replaces) the resource at `path`.
    pub fn insert(&mut self, path: &str, body: &Value) {
        self.resources.insert(path.to_owned(), body.to_json());
    }

    /// Adds (or replaces) a resource given as text, which need not be
    /// JSON (a test serves a broken one).
    pub fn insert_text(&mut self, path: &str, body: &str) {
        self.resources.insert(path.to_owned(), body.to_owned());
    }

    /// The paths of every resource, in order.
    pub fn paths(&self) -> Vec<String> {
        self.resources.keys().cloned().collect()
    }

    /// The resource at `path`, parsed.
    pub fn resource(&self, path: &str) -> Option<Value> {
        self.resources.get(path).and_then(|t| json::parse(t).ok())
    }

    /// Answers one GET: 200 with the resource, or 404 with a Redfish
    /// error body. The path must match exactly; a fragment (`#...`) or a
    /// query is not stripped. Counted either way.
    pub fn serve(&self, path: &str) -> Response {
        if let Ok(mut served) = self.served.lock() {
            *served.entry(path.to_owned()).or_insert(0) += 1;
        }
        match self.resources.get(path) {
            Some(body) => Response {
                status: 200,
                body: body.clone(),
            },
            None => Response {
                status: 404,
                body: json::object([(
                    "error",
                    json::object([
                        ("code", Value::from("Base.1.24.0.ResourceNotFound")),
                        (
                            "message",
                            Value::from(format!("The requested resource {path} was not found.")),
                        ),
                    ]),
                )])
                .to_json(),
            },
        }
    }

    /// GETs answered so far, in all.
    pub fn served_total(&self) -> u32 {
        self.served.lock().map(|s| s.values().sum()).unwrap_or(0)
    }

    /// GETs answered so far for `path`.
    pub fn served(&self, path: &str) -> u32 {
        self.served
            .lock()
            .map(|s| s.get(path).copied().unwrap_or(0))
            .unwrap_or(0)
    }

    /// Every path asked for more than once, with its count.
    pub fn served_twice(&self) -> Vec<(String, u32)> {
        self.served
            .lock()
            .map(|s| {
                s.iter()
                    .filter(|(_, n)| **n > 1)
                    .map(|(p, n)| (p.clone(), *n))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Sets every count back to zero.
    pub fn reset_counts(&self) {
        if let Ok(mut served) = self.served.lock() {
            served.clear();
        }
    }
}

impl Transport for &Tree {
    fn get(&mut self, path: &str) -> Result<Response, TransportError> {
        Ok(self.serve(path))
    }
}

/// A fleet and, kept apart from it, what the planter did to it.
#[derive(Clone, Debug)]
pub struct Fleet {
    pub servers: Vec<Server>,
    planted: Vec<Planted>,
}

impl Fleet {
    /// The fleet of `seed`, with its seven planted faults.
    pub fn generate(seed: u64) -> Fleet {
        Fleet::build(seed, true)
    }

    /// The fleet of `seed` with its noise and no fault at all.
    pub fn healthy(seed: u64) -> Fleet {
        Fleet::build(seed, false)
    }

    /// What the planter did. Tests read this to grade your diagnosis;
    /// your code never may.
    pub fn planted(&self) -> &[Planted] {
        &self.planted
    }

    fn build(seed: u64, with_faults: bool) -> Fleet {
        let mut rng = Rng::new(seed);
        let canary = rng.below(SERVERS as u64) as usize;
        let mut states: Vec<State> = (0..SERVERS)
            .map(|i| State::healthy(&mut rng, i, i == canary))
            .collect();
        let planted = if with_faults {
            faults::plant(&mut rng, &mut states, canary)
        } else {
            Vec::new()
        };
        let servers = states.iter().map(State::render).collect();
        Fleet { servers, planted }
    }
}

// ----------------------------------------------------------------------
// The state a server is rendered from. The planter changes it.

/// One kernel log line, with its seconds since boot.
#[derive(Clone, Debug)]
pub(crate) struct LogLine {
    pub(crate) at: f64,
    pub(crate) text: String,
}

/// One SEL record before it is laid out.
#[derive(Clone, Debug)]
pub(crate) enum SelEntry {
    System {
        at: u32,
        sensor_type: u8,
        sensor: u8,
        dir_type: u8,
        data: [u8; 3],
    },
    Oem {
        kind: u8,
        at: u32,
        data: [u8; 9],
    },
}

/// One link's state in sysfs.
#[derive(Clone, Debug)]
pub(crate) struct Link {
    pub(crate) speed: &'static str,
    pub(crate) width: u8,
    /// Correctable AER counts by name (RxErr, BadTLP, BadDLLP, ...).
    pub(crate) aer: Vec<(&'static str, u64)>,
}

/// One drive's SMART numbers.
#[derive(Clone, Debug)]
pub(crate) struct Drive {
    pub(crate) critical_warning: u8,
    pub(crate) temperature_k: u16,
    pub(crate) spare: u8,
    pub(crate) spare_threshold: u8,
    pub(crate) used: u8,
    pub(crate) units_read: u128,
    pub(crate) units_written: u128,
    pub(crate) power_cycles: u128,
    pub(crate) power_on_hours: u128,
    pub(crate) unsafe_shutdowns: u128,
    pub(crate) media_errors: u128,
    pub(crate) error_log_entries: u128,
    pub(crate) health: &'static str,
}

#[derive(Clone, Debug)]
pub(crate) struct State {
    pub(crate) index: usize,
    pub(crate) name: String,
    pub(crate) firmware: [String; 4],
    pub(crate) log: Vec<LogLine>,
    pub(crate) sel: Vec<SelEntry>,
    /// Health of each DIMM by locator, when not OK.
    pub(crate) dimm_health: BTreeMap<String, &'static str>,
    pub(crate) inlet_c: u8,
    pub(crate) delta_c: u8,
    /// Each fan's raw SDR reading (100 RPM a count), `None` if missed.
    pub(crate) fans: [Option<u8>; 6],
    pub(crate) fan_health: [&'static str; 6],
    /// Each supply: has input.
    pub(crate) psu_input: [bool; 4],
    pub(crate) drives: Vec<Drive>,
    /// Each GPU: present, and its performance state (0 busy, 8 idle).
    pub(crate) gpus: [(bool, u8); 4],
    /// Each slot's link, by address.
    pub(crate) links: BTreeMap<&'static str, Link>,
}

/// The SEL's clock: 10:00 UTC on 9 December 2026, one day before the
/// collection.
pub(crate) const SEL_START: u32 = 1_796_810_400;
/// SEL entries on one page of the Redfish collection.
pub const SEL_PAGE: usize = 2;
/// Seconds the kernel has been up when the log is collected (a day).
pub(crate) const UPTIME: f64 = 86_400.0;

impl State {
    fn healthy(rng: &mut Rng, index: usize, canary: bool) -> State {
        let name = format!("node{:02}", index + 1);
        let mut firmware = FLEET_FIRMWARE.map(str::to_owned);
        if canary {
            // One server tries the next BIOS first: ahead of the fleet,
            // not behind it.
            firmware[0] = "2.10.0".to_owned();
        }
        let mut links = BTreeMap::new();
        for slot in &model::SLOTS {
            links.insert(
                slot.address,
                Link {
                    speed: "32.0 GT/s PCIe",
                    width: slot.max_width,
                    aer: Vec::new(),
                },
            );
        }
        let drives = (0..4)
            .map(|_| {
                let used = rng.range(1, 30) as u8;
                Drive {
                    critical_warning: 0,
                    temperature_k: rng.range(308, 322) as u16,
                    spare: if rng.chance(0.7) {
                        100
                    } else {
                        rng.range(95, 99) as u8
                    },
                    spare_threshold: 10,
                    used,
                    units_read: u128::from(rng.range(10_000_000, 900_000_000)),
                    units_written: u128::from(rng.range(10_000_000, 900_000_000)),
                    power_cycles: u128::from(rng.range(20, 200)),
                    power_on_hours: u128::from(rng.range(2_000, 30_000)),
                    unsafe_shutdowns: u128::from(rng.range(0, 12)),
                    media_errors: 0,
                    error_log_entries: if rng.chance(0.4) {
                        u128::from(rng.range(1, 3_000))
                    } else {
                        0
                    },
                    health: "OK",
                }
            })
            .collect();
        let mut state = State {
            index,
            name,
            firmware,
            log: Vec::new(),
            sel: Vec::new(),
            dimm_health: BTreeMap::new(),
            inlet_c: rng.range(20, 27) as u8,
            delta_c: rng.range(17, 23) as u8,
            fans: [0; 6].map(|_| Some(rng.range(50, 60) as u8)),
            fan_health: ["OK"; 6],
            psu_input: [true; 4],
            drives,
            gpus: [(true, 0); 4],
            links,
        };
        state.boot_lines();
        state.noise(rng);
        state
    }

    fn line(&mut self, at: f64, text: String) {
        self.log.push(LogLine { at, text });
    }

    fn boot_lines(&mut self) {
        self.line(0.0, "Linux version 7.0.0 (the model's build)".to_owned());
        self.line(
            0.000_000,
            "Command line: BOOT_IMAGE=/vmlinuz-7.0.0 ro quiet".to_owned(),
        );
        self.line(
            0.412_006,
            "mce: CPU0: Thermal monitoring enabled (TM1)".to_owned(),
        );
        self.line(2.104_331, "EDAC MC: Ver: 3.0.0".to_owned());
        self.line(2.218_870, "EDAC MC0: Giving out device to module model_edac controller model_edac: DEV 0000:00:00.0 (INTERRUPT)".to_owned());
        self.line(2.218_904, "EDAC MC1: Giving out device to module model_edac controller model_edac: DEV 0000:80:00.0 (INTERRUPT)".to_owned());
        // A management NIC whose driver names its chip's version "XID":
        // not an NVIDIA Xid.
        self.line(
            3.967_660,
            "r8169 0000:05:00.0 eth0: RTL8168h/8111h, (removed), XID 541, IRQ 57".to_owned(),
        );
        self.line(
            9.442_706,
            "NVRM: loading NVIDIA UNIX Open Kernel Module for x86_64 (the model's driver)"
                .to_owned(),
        );
    }

    /// The noise every healthy server may carry.
    fn noise(&mut self, rng: &mut Rng) {
        // A few stray correctable errors.
        if rng.chance(0.5) {
            for _ in 0..rng.range(1, 3) {
                let place = random_dimm(rng);
                let at = rng.unit() * UPTIME;
                // Now and then the labels file names the slot's
                // neighbour.
                let label = if rng.chance(0.15) {
                    neighbour(place)
                } else {
                    locator(place)
                };
                let page = rng.range(0x1000, 0xfffff);
                self.edac_line(at, place, 1, false, &label, page, rng);
            }
        }
        // A weak cell: many corrected errors, all in one page.
        if rng.chance(0.15) {
            let place = random_dimm(rng);
            let page = rng.range(0x1000, 0xfffff);
            let offset = rng.range(0, 0xfff) & !7;
            let lines = rng.range(6, 12);
            let mut at = rng.unit() * UPTIME / 4.0;
            for _ in 0..lines {
                let count = rng.range(12, 30) as u32;
                let line = format!(
                    "EDAC MC{}: {count} CE on {} (csrow:{} channel:{} page:0x{page:x} offset:0x{offset:x} grain:8 syndrome:0x{:x})",
                    place.0 - 1,
                    locator(place),
                    csrow_of(place, rng),
                    place.1,
                    0x6ec3
                );
                self.line(at, line);
                at += rng.range(600, 4_000) as f64;
            }
        }
        // An error the driver could not place.
        if rng.chance(0.1) {
            let at = rng.unit() * UPTIME;
            let page = rng.range(0x1000, 0xfffff);
            self.line(
                at,
                format!(
                    "EDAC MC{}: 1 CE memory read error on unknown memory ( page:0x{page:x} offset:0x0 grain:8 syndrome:0x0)",
                    rng.below(2)
                ),
            );
        }
        // A hot day in the hall: the inlet passes its upper non-critical
        // threshold (35 degrees C), and the SEL says so.
        if rng.chance(0.2) {
            self.inlet_c = rng.range(35, 37) as u8;
            let raw = temp_raw(self.inlet_c);
            let at = SEL_START + rng.range(30_000, 50_000) as u32;
            self.sel.push(SelEntry::System {
                at,
                sensor_type: 0x01,
                sensor: model::INLET_SENSOR,
                dir_type: 0x01,
                data: [0x50 | 0x07, raw, INLET_UNC],
            });
        }
        // A reading the BMC missed.
        if rng.chance(0.15) {
            let fan = rng.below(6) as usize;
            self.fans[fan] = None;
        }
        // A supply that lost its input for a few seconds, and got it back.
        if rng.chance(0.15) {
            let psu = rng.range(1, 4) as u8;
            let at = SEL_START + rng.range(1_000, 80_000) as u32;
            for (dir, after) in [(0x6F, 0), (0x80 | 0x6F, rng.range(2, 30) as u32)] {
                self.sel.push(SelEntry::System {
                    at: at + after,
                    sensor_type: 0x08,
                    sensor: model::psu_sensor(psu),
                    dir_type: dir,
                    data: [0x03, 0xFF, 0xFF],
                });
            }
        }
        // A drive with a media error or two, long ago, and nothing since.
        if rng.chance(0.1) {
            let bay = rng.below(4) as usize;
            self.drives[bay].media_errors = u128::from(rng.range(1, 3));
        }
        // An idle GPU, its link dropped to 2.5 GT/s at full width.
        if rng.chance(0.25) {
            let gpu = rng.below(4) as usize;
            self.gpus[gpu].1 = 8;
            if let Some(link) = self.links.get_mut(model::SLOTS[gpu].address) {
                link.speed = "2.5 GT/s PCIe";
            }
        }
        // An application's GPU error: the application is restarted, the
        // GPU is fine.
        if rng.chance(0.2) {
            let gpu = rng.below(4) as usize;
            let xid = *rng.pick(&[13u32, 31, 43]);
            let at = rng.unit() * UPTIME;
            let bus = &model::SLOTS[gpu].address[..10];
            let pid = rng.range(1_000, 60_000);
            let pci = xid_prefix(self.index);
            self.line(at, format!("NVRM: Xid ({pci}{bus}): {xid}, pid {pid}"));
        }
        // A few corrected errors on a good link.
        if rng.chance(0.3) {
            let slot = rng.pick(&model::SLOTS);
            if let Some(link) = self.links.get_mut(slot.address) {
                link.aer.push(("RxErr", rng.range(1, 5)));
            }
        }
        // A record the BMC made before its clock was set.
        if rng.chance(0.3) {
            self.sel.push(SelEntry::System {
                at: rng.range(40, 400) as u32,
                sensor_type: 0x12,
                sensor: 0x01,
                dir_type: 0x6F,
                data: [0x01, 0xFF, 0xFF],
            });
        }
        // Every BMC of the model writes one OEM record a day.
        self.sel.push(SelEntry::Oem {
            kind: 0xC1,
            at: SEL_START + 3_600,
            data: [0x00, 0x00, 0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66],
        });
    }

    /// Adds an EDAC line for `count` errors at `place`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn edac_line(
        &mut self,
        at: f64,
        place: (u8, u8, u8),
        count: u32,
        ue: bool,
        label: &str,
        page: u64,
        rng: &mut Rng,
    ) {
        let offset = rng.range(0, 0xfff) & !7;
        let csrow = csrow_of(place, rng);
        let text = if ue {
            format!(
                "EDAC MC{}: {count} UE on {label} (csrow:{csrow} channel:{} page:0x{page:x} offset:0x{offset:x} grain:8)",
                place.0 - 1,
                place.1
            )
        } else {
            format!(
                "EDAC MC{}: {count} CE on {label} (csrow:{csrow} channel:{} page:0x{page:x} offset:0x{offset:x} grain:8 syndrome:0x{:x})",
                place.0 - 1,
                place.1,
                rng.range(1, 0xffff)
            )
        };
        self.line(at, text);
    }

    /// Lays everything out in the formats a real server gives.
    fn render(&self) -> Server {
        let (entry, table) = self.smbios();
        let (sdr, readings) = self.sdr();
        Server {
            name: self.name.clone(),
            smbios_entry_point: entry,
            dmi_table: table,
            sdr,
            readings,
            sel: self.sel_bytes(),
            kernel_log: self.kernel_log(),
            pcie: self.pcie(),
            nvme: self.nvme(),
            nvidia_smi: self.nvidia_smi(),
            redfish: self.redfish(),
        }
    }

    // ------------------------------------------------------------------
    // SMBIOS, DSP0134 3.10.0.

    fn smbios(&self) -> (Vec<u8>, Vec<u8>) {
        let mut table = Vec::new();
        let mut handle = 0u16;
        let mut next = || {
            handle += 1;
            handle
        };
        // Type 0, Platform Firmware Information, length 1Ah.
        let bios = &self.firmware[0];
        let mut parts = bios.split('.').map(|p| p.parse::<u8>().unwrap_or(0));
        let (major, minor) = (parts.next().unwrap_or(0), parts.next().unwrap_or(0));
        let mut f = vec![0u8; 0x1A - 4];
        f[0] = 1; // 04h Vendor
        f[1] = 2; // 05h Firmware Version
        f[4] = 3; // 08h Firmware Release Date
        f[5] = 0x3F; // 09h ROM size: 64 KiB × 64 = 4 MiB
        f[6..14].copy_from_slice(&((1u64 << 7) | (1 << 11)).to_le_bytes()); // 0Ah
        f[0x14 - 4] = major;
        f[0x15 - 4] = minor;
        f[0x16 - 4] = 0xFF;
        f[0x17 - 4] = 0xFF;
        table.extend(structure(
            0,
            next(),
            &f,
            &["Learn Model Firmware", bios.as_str(), "11/02/2026"],
        ));
        // Type 1, System Information, length 1Bh. The UUID, like every
        // serial number in these tables, is synthetic: made from the
        // server's index, not taken from any machine.
        let mut f = vec![0u8; 0x1B - 4];
        f[0] = 1;
        f[1] = 2;
        f[2] = 3;
        f[3] = 4;
        for (i, b) in f[4..20].iter_mut().enumerate() {
            *b = (self.index as u8)
                .wrapping_mul(17)
                .wrapping_add((i as u8).wrapping_mul(29));
        }
        f[0x18 - 4] = 0x06; // Wake-up Type: Power Switch
        f[0x19 - 4] = 5;
        f[0x1A - 4] = 6;
        let serial = format!("MS{:06}", 4_100 + self.index);
        table.extend(structure(
            1,
            next(),
            &f,
            &[
                "Learn Model Systems",
                "LM-4G model server",
                "1.0",
                serial.as_str(),
                "LM-4G-700W",
                "Model GPU nodes",
            ],
        ));
        // Type 4, Processor Information, length 33h, one per socket.
        for socket in 1..=model::SOCKETS {
            let mut f = vec![0u8; 0x33 - 4];
            f[0] = 1; // Socket Designation
            f[1] = 0x03; // Central Processor
            f[2] = 0x01; // Family: Other
            f[3] = 2; // Manufacturer
            f[0x10 - 4] = 3; // Version
            f[0x12 - 4..0x14 - 4].copy_from_slice(&100u16.to_le_bytes());
            f[0x14 - 4..0x16 - 4].copy_from_slice(&3_700u16.to_le_bytes());
            f[0x16 - 4..0x18 - 4].copy_from_slice(&2_400u16.to_le_bytes());
            f[0x18 - 4] = 0x41; // populated, enabled
            f[0x19 - 4] = 0x01;
            for at in [0x1A, 0x1C, 0x1E] {
                f[at - 4..at - 2].copy_from_slice(&0xFFFFu16.to_le_bytes());
            }
            f[0x23 - 4] = 64;
            f[0x24 - 4] = 64;
            f[0x25 - 4] = 128;
            f[0x28 - 4..0x2A - 4].copy_from_slice(&1u16.to_le_bytes());
            f[0x2A - 4..0x2C - 4].copy_from_slice(&64u16.to_le_bytes());
            f[0x2C - 4..0x2E - 4].copy_from_slice(&64u16.to_le_bytes());
            f[0x2E - 4..0x30 - 4].copy_from_slice(&128u16.to_le_bytes());
            f[0x30 - 4..0x32 - 4].copy_from_slice(&128u16.to_le_bytes());
            let name = format!("CPU{socket}");
            table.extend(structure(
                4,
                next(),
                &f,
                &[name.as_str(), "Model CPU Co.", "Model 64-core processor"],
            ));
        }
        // Per socket: type 16 (the array), its 24 type 17 devices, and
        // type 19 (where the array is mapped).
        for socket in 1..=model::SOCKETS {
            let array = next();
            let mut f = vec![0u8; 0x17 - 4];
            f[0] = 0x03; // System board
            f[1] = 0x03; // System memory
            f[2] = 0x06; // Multi-bit ECC
            f[3..7].copy_from_slice(&0x8000_0000u32.to_le_bytes());
            f[7..9].copy_from_slice(&0xFFFEu16.to_le_bytes());
            f[9..11].copy_from_slice(&24u16.to_le_bytes());
            f[11..19].copy_from_slice(&(3u64 << 40).to_le_bytes());
            table.extend(structure(16, array, &f, &[]));
            for channel in 0..model::CHANNELS {
                for slot in 1..=model::SLOTS_PER_CHANNEL {
                    let place = (socket, channel, slot);
                    let mut f = vec![0u8; 0x64 - 4];
                    f[0..2].copy_from_slice(&array.to_le_bytes());
                    f[2..4].copy_from_slice(&0xFFFEu16.to_le_bytes());
                    f[4..6].copy_from_slice(&80u16.to_le_bytes()); // 08h Total Width
                    f[6..8].copy_from_slice(&64u16.to_le_bytes()); // 0Ah Data Width
                    f[8..10].copy_from_slice(&0x7FFFu16.to_le_bytes()); // 0Ch Size
                    f[0x0E - 4] = 0x09; // DIMM
                    f[0x10 - 4] = 1; // Device Locator
                    f[0x11 - 4] = 2; // Bank Locator
                    f[0x12 - 4] = 0x22; // DDR5
                    f[0x13 - 4..0x15 - 4].copy_from_slice(&0x0080u16.to_le_bytes());
                    f[0x15 - 4..0x17 - 4].copy_from_slice(&6_400u16.to_le_bytes());
                    f[0x17 - 4] = 3; // Manufacturer
                    f[0x18 - 4] = 4; // Serial Number
                    f[0x1A - 4] = 5; // Part Number
                    f[0x1B - 4] = 2; // two ranks
                    f[0x1C - 4..0x20 - 4].copy_from_slice(&65_536u32.to_le_bytes());
                    // 20h Configured Memory Speed: the model's, with two
                    // DIMMs on each channel.
                    f[0x20 - 4..0x22 - 4].copy_from_slice(&4_400u16.to_le_bytes());
                    let name = locator(place);
                    // A synthetic serial: server, socket, channel, slot.
                    let serial = format!(
                        "{:02X}{:02X}{:02X}{:02X}",
                        self.index, socket, channel, slot
                    );
                    let bank = format!("P{}_CHANNEL_{}", socket - 1, letter(channel));
                    table.extend(structure(
                        17,
                        next(),
                        &f,
                        &[
                            name.as_str(),
                            bank.as_str(),
                            "Model DRAM Co.",
                            serial.as_str(),
                            "M64G-6400R",
                        ],
                    ));
                }
            }
            let mut f = vec![0u8; 0x0F - 4];
            let start = u32::from(socket - 1) * 0x6000_0000;
            f[0..4].copy_from_slice(&start.to_le_bytes());
            f[4..8].copy_from_slice(&(start + 0x5FFF_FFFF).to_le_bytes());
            f[8..10].copy_from_slice(&array.to_le_bytes());
            f[10] = 24;
            table.extend(structure(19, next(), &f, &[]));
        }
        table.extend(structure(127, next(), &[], &[]));

        let mut entry = vec![0u8; 0x18];
        entry[0..5].copy_from_slice(b"_SM3_");
        entry[6] = 0x18;
        entry[7] = 3;
        entry[8] = 10;
        entry[9] = 0;
        entry[0x0A] = 0x01;
        entry[0x0C..0x10].copy_from_slice(&(table.len() as u32).to_le_bytes());
        entry[0x10..0x18].copy_from_slice(&0x7FBA_F000u64.to_le_bytes());
        let sum = entry.iter().fold(0u8, |s, b| s.wrapping_add(*b));
        entry[5] = 0u8.wrapping_sub(sum);
        (entry, table)
    }

    // ------------------------------------------------------------------
    // IPMI: the SDR repository and the readings.

    fn sdr(&self) -> (Vec<u8>, Vec<(u8, Option<u8>)>) {
        let mut sdr = Vec::new();
        let mut readings = Vec::new();
        let mut id = 0u16;
        let mut add = |record: Vec<u8>| {
            id += 1;
            let mut r = record;
            r[0..2].copy_from_slice(&id.to_le_bytes());
            sdr.extend(r);
        };
        // Temperatures: (5x − 200 × 10^−1) × 10^−1 degrees C, so a reading
        // of v degrees is the raw byte 2v + 4.
        let temp = Factors {
            m: 5,
            b: -200,
            b_exp: -1,
            r_exp: -1,
        };
        add(full_sensor(
            model::INLET_SENSOR,
            0x01,
            0x01, // degrees C
            temp,
            [Some(94), Some(84), Some(INLET_UNC), None, None, None],
            "Inlet Temp",
        ));
        readings.push((model::INLET_SENSOR, Some(temp_raw(self.inlet_c))));
        add(full_sensor(
            model::EXHAUST_SENSOR,
            0x01,
            0x01,
            temp,
            [Some(154), Some(144), Some(134), None, None, None],
            "Exhaust Temp",
        ));
        readings.push((
            model::EXHAUST_SENSOR,
            Some(temp_raw(self.inlet_c + self.delta_c)),
        ));
        for n in 1..=model::FANS {
            add(full_sensor(
                model::fan_sensor(n),
                0x04,
                0x12, // RPM
                Factors {
                    m: 100,
                    b: 0,
                    b_exp: 0,
                    r_exp: 0,
                },
                [None, None, None, Some(3), Some(5), Some(8)],
                &format!("Fan{n}"),
            ));
            readings.push((model::fan_sensor(n), self.fans[usize::from(n - 1)]));
        }
        // The 12 V rail: 6x × 10^−2 V.
        add(full_sensor(
            model::RAIL_SENSOR,
            0x02,
            0x04, // volts
            Factors {
                m: 6,
                b: 0,
                b_exp: 0,
                r_exp: -2,
            },
            [None, Some(220), None, None, Some(180), None],
            "12V",
        ));
        readings.push((model::RAIL_SENSOR, Some(200)));
        // The BMC itself, as a management controller device locator.
        let name = b"BMC";
        let mut r = vec![0u8; 5 + 11];
        r[2] = 0x51;
        r[3] = 0x12;
        r[5] = 0x20;
        r[8] = 0x5F;
        r[12] = 0x2E;
        r[15] = 0xC0 | name.len() as u8;
        r.extend_from_slice(name);
        r[4] = (r.len() - 5) as u8;
        add(r);
        (sdr, readings)
    }

    fn sel_bytes(&self) -> Vec<u8> {
        let mut entries = self.sel.clone();
        entries.sort_by_key(|e| match e {
            SelEntry::System { at, .. } | SelEntry::Oem { at, .. } => *at,
        });
        let mut out = Vec::new();
        for (i, entry) in entries.iter().enumerate() {
            let id = 0x0100u16 + i as u16;
            let mut r = [0u8; 16];
            r[0..2].copy_from_slice(&id.to_le_bytes());
            match entry {
                SelEntry::System {
                    at,
                    sensor_type,
                    sensor,
                    dir_type,
                    data,
                } => {
                    r[2] = 0x02;
                    r[3..7].copy_from_slice(&at.to_le_bytes());
                    r[7..9].copy_from_slice(&0x0020u16.to_le_bytes());
                    r[9] = 0x04;
                    r[10] = *sensor_type;
                    r[11] = *sensor;
                    r[12] = *dir_type;
                    r[13..16].copy_from_slice(data);
                }
                SelEntry::Oem { kind, at, data } => {
                    r[2] = *kind;
                    r[3..7].copy_from_slice(&at.to_le_bytes());
                    r[7..16].copy_from_slice(data);
                }
            }
            out.extend_from_slice(&r);
        }
        out
    }

    // ------------------------------------------------------------------
    // The kernel's view.

    fn kernel_log(&self) -> String {
        let mut lines = self.log.clone();
        lines.sort_by(|a, b| a.at.total_cmp(&b.at));
        let mut out = String::new();
        for line in lines {
            let micros = (line.at * 1e6).round() as u64;
            out.push_str(&format!(
                "[{:>5}.{:06}] {}\n",
                micros / 1_000_000,
                micros % 1_000_000,
                line.text
            ));
        }
        out
    }

    fn pcie(&self) -> Vec<PcieDevice> {
        let mut devices = Vec::new();
        for (i, slot) in model::SLOTS.iter().enumerate() {
            if slot.kind == CardKind::Gpu && !self.gpus[i].0 {
                // Off the bus: gone from the tree.
                continue;
            }
            let link = &self.links[slot.address];
            let mut aer = String::new();
            let names = [
                "RxErr",
                "BadTLP",
                "BadDLLP",
                "Rollover",
                "Timeout",
                "NonFatalErr",
                "CorrIntErr",
                "HeaderOF",
            ];
            let mut total = 0;
            for name in names {
                let n: u64 = link
                    .aer
                    .iter()
                    .filter(|(k, _)| *k == name)
                    .map(|(_, v)| v)
                    .sum();
                total += n;
                aer.push_str(&format!("{name} {n}\n"));
            }
            aer.push_str(&format!("TOTAL_ERR_COR {total}\n"));
            devices.push(PcieDevice {
                address: slot.address.to_owned(),
                files: vec![
                    ("current_link_speed".to_owned(), format!("{}\n", link.speed)),
                    ("current_link_width".to_owned(), format!("{}\n", link.width)),
                    ("max_link_speed".to_owned(), format!("{}\n", slot.max_speed)),
                    ("max_link_width".to_owned(), format!("{}\n", slot.max_width)),
                    ("aer_dev_correctable".to_owned(), aer),
                ],
            });
        }
        devices
    }

    fn nvme(&self) -> Vec<NvmeLog> {
        let bays = model::SLOTS.iter().filter(|s| s.kind == CardKind::Nvme);
        bays.zip(&self.drives)
            .enumerate()
            .map(|(i, (slot, d))| {
                let mut p = vec![0u8; 512];
                p[0] = d.critical_warning;
                p[1..3].copy_from_slice(&d.temperature_k.to_le_bytes());
                p[3] = d.spare;
                p[4] = d.spare_threshold;
                p[5] = d.used;
                let counters = [
                    (32, d.units_read),
                    (48, d.units_written),
                    (64, d.units_read * 9),
                    (80, d.units_written * 7),
                    (96, d.power_on_hours * 3),
                    (112, d.power_cycles),
                    (128, d.power_on_hours),
                    (144, d.unsafe_shutdowns),
                    (160, d.media_errors),
                    (176, d.error_log_entries),
                ];
                for (at, value) in counters {
                    p[at..at + 16].copy_from_slice(&value.to_le_bytes());
                }
                // Temperature sensor 1 (bytes 201:200) as the composite.
                p[200..202].copy_from_slice(&d.temperature_k.to_le_bytes());
                NvmeLog {
                    device: format!("nvme{i}"),
                    address: slot.address.to_owned(),
                    page: p,
                }
            })
            .collect()
    }

    fn nvidia_smi(&self) -> String {
        let present = self.gpus.iter().filter(|g| g.0).count();
        let mut out = format!(
            "==============NVSMI LOG==============\n\nDriver Version                            : the model's\nAttached GPUs                             : {present}\n"
        );
        for (i, slot) in model::SLOTS.iter().enumerate().take(4) {
            let (here, pstate) = self.gpus[i];
            if !here {
                continue;
            }
            let link = &self.links[slot.address];
            let bus = format!("0000{}", slot.address.to_ascii_uppercase());
            let generation = match link.speed {
                "2.5 GT/s PCIe" => 1,
                "5.0 GT/s PCIe" => 2,
                "8.0 GT/s PCIe" => 3,
                "16.0 GT/s PCIe" => 4,
                _ => 5,
            };
            out.push_str(&format!(
                "GPU {bus}\n    Product Name                          : Model GPU 700W\n    Performance State                     : P{pstate}\n    PCI\n        Bus Id                            : {bus}\n        GPU Link Info\n            PCIe Generation\n                Max                       : 5\n                Current                   : {generation}\n            Link Width\n                Max                       : 16x\n                Current                   : {}x\n",
                link.width
            ));
        }
        out
    }

    // ------------------------------------------------------------------
    // Redfish, schema bundle 2026.2.

    fn redfish(&self) -> Tree {
        let mut tree = Tree::new();
        let n = &self.name;
        let root = "/redfish/v1/";
        let systems = "/redfish/v1/Systems".to_owned();
        let system = format!("/redfish/v1/Systems/{n}");
        let memory = format!("{system}/Memory");
        let chassis_list = "/redfish/v1/Chassis".to_owned();
        let chassis = format!("/redfish/v1/Chassis/{n}");
        let thermal = format!("{chassis}/ThermalSubsystem");
        let fans = format!("{thermal}/Fans");
        let power = format!("{chassis}/PowerSubsystem");
        let psus = format!("{power}/PowerSupplies");
        let pcie = format!("{chassis}/PCIeDevices");
        let drives = format!("{chassis}/Drives");
        let managers = "/redfish/v1/Managers".to_owned();
        let bmc = "/redfish/v1/Managers/bmc".to_owned();
        let logs = format!("{bmc}/LogServices");
        let sel = format!("{logs}/SEL");
        let entries = format!("{sel}/Entries");
        let update = "/redfish/v1/UpdateService".to_owned();
        let inventory = format!("{update}/FirmwareInventory");
        let sessions_service = "/redfish/v1/SessionService".to_owned();
        let sessions = format!("{sessions_service}/Sessions");

        tree.insert(
            root,
            &json::object([
                ("@odata.id", Value::from(root)),
                (
                    "@odata.type",
                    Value::from("#ServiceRoot.v1_22_0.ServiceRoot"),
                ),
                ("Id", Value::from("RootService")),
                ("Name", Value::from("Root Service")),
                ("RedfishVersion", Value::from("1.25.0")),
                ("Systems", link(&systems)),
                ("Chassis", link(&chassis_list)),
                ("Managers", link(&managers)),
                ("UpdateService", link(&update)),
                ("SessionService", link(&sessions_service)),
                ("Links", json::object([("Sessions", link(&sessions))])),
            ]),
        );

        // Memory.
        let mut members = Vec::new();
        let mut worst_memory = "OK";
        for socket in 1..=model::SOCKETS {
            for channel in 0..model::CHANNELS {
                for slot in 1..=model::SLOTS_PER_CHANNEL {
                    let name = locator((socket, channel, slot));
                    let path = format!("{memory}/{name}");
                    let health = self.dimm_health.get(&name).copied().unwrap_or("OK");
                    worst_memory = worse(worst_memory, health);
                    tree.insert(
                        &path,
                        &json::object([
                            ("@odata.id", Value::from(path.as_str())),
                            ("@odata.type", Value::from("#Memory.v1_24_0.Memory")),
                            ("Id", Value::from(name.as_str())),
                            ("Name", Value::from(format!("DIMM {name}"))),
                            ("CapacityMiB", Value::Int(65_536)),
                            ("MemoryDeviceType", Value::from("DDR5")),
                            (
                                "Location",
                                json::object([(
                                    "PartLocation",
                                    json::object([("ServiceLabel", Value::from(name.as_str()))]),
                                )]),
                            ),
                            ("Status", status("Enabled", health)),
                        ]),
                    );
                    members.push(link(&path));
                }
            }
        }
        tree.insert(
            &memory,
            &collection(&memory, "MemoryCollection", "Memory", members),
        );

        // Fans.
        let mut members = Vec::new();
        let mut worst_fans = "OK";
        for i in 0..usize::from(model::FANS) {
            let path = format!("{fans}/Fan{}", i + 1);
            let health = self.fan_health[i];
            worst_fans = worse(worst_fans, health);
            // The model's fans run at their raw reading as a percentage of
            // 10 000 RPM.
            let reading = self.fans[i].map_or(Value::Null, |r| Value::Int(i64::from(r)));
            tree.insert(
                &path,
                &json::object([
                    ("@odata.id", Value::from(path.as_str())),
                    ("@odata.type", Value::from("#Fan.v1_6_0.Fan")),
                    ("Id", Value::from(format!("Fan{}", i + 1))),
                    ("Name", Value::from(format!("Fan {}", i + 1))),
                    ("SpeedPercent", json::object([("Reading", reading)])),
                    ("Status", status("Enabled", health)),
                ]),
            );
            members.push(link(&path));
        }
        tree.insert(&fans, &collection(&fans, "FanCollection", "Fans", members));
        tree.insert(
            &thermal,
            &json::object([
                ("@odata.id", Value::from(thermal.as_str())),
                (
                    "@odata.type",
                    Value::from("#ThermalSubsystem.v1_5_0.ThermalSubsystem"),
                ),
                ("Id", Value::from("ThermalSubsystem")),
                ("Name", Value::from("Thermal subsystem")),
                ("Fans", link(&fans)),
                ("Status", rollup("OK", worst_fans)),
            ]),
        );

        // Power supplies.
        let mut members = Vec::new();
        let mut worst_power = "OK";
        for i in 0..usize::from(model::PSUS) {
            let path = format!("{psus}/PSU{}", i + 1);
            let (input, health) = if self.psu_input[i] {
                ("Normal", "OK")
            } else {
                ("LossOfInput", "Warning")
            };
            worst_power = worse(worst_power, health);
            tree.insert(
                &path,
                &json::object([
                    ("@odata.id", Value::from(path.as_str())),
                    (
                        "@odata.type",
                        Value::from("#PowerSupply.v1_8_0.PowerSupply"),
                    ),
                    ("Id", Value::from(format!("PSU{}", i + 1))),
                    ("Name", Value::from(format!("Power supply {}", i + 1))),
                    ("LineInputStatus", Value::from(input)),
                    ("PowerCapacityWatts", Value::Int(2_600)),
                    ("Status", status("Enabled", health)),
                ]),
            );
            members.push(link(&path));
        }
        tree.insert(
            &psus,
            &collection(&psus, "PowerSupplyCollection", "Power supplies", members),
        );
        tree.insert(
            &power,
            &json::object([
                ("@odata.id", Value::from(power.as_str())),
                (
                    "@odata.type",
                    Value::from("#PowerSubsystem.v1_2_0.PowerSubsystem"),
                ),
                ("Id", Value::from("PowerSubsystem")),
                ("Name", Value::from("Power subsystem")),
                ("PowerSupplies", link(&psus)),
                ("Status", rollup("OK", worst_power)),
            ]),
        );

        // PCIe devices.
        let mut members = Vec::new();
        for (i, slot) in model::SLOTS.iter().enumerate() {
            let id = slot.label.replace(' ', "");
            let path = format!("{pcie}/{id}");
            let present = slot.kind != CardKind::Gpu || self.gpus[i].0;
            let mut body = vec![
                ("@odata.id", Value::from(path.as_str())),
                ("@odata.type", Value::from("#PCIeDevice.v1_23_0.PCIeDevice")),
                ("Id", Value::from(id.as_str())),
                ("Name", Value::from(slot.label)),
            ];
            if present {
                let link_state = &self.links[slot.address];
                let generation = match link_state.speed {
                    "2.5 GT/s PCIe" => "Gen1",
                    "16.0 GT/s PCIe" => "Gen4",
                    _ => "Gen5",
                };
                body.push((
                    "PCIeInterface",
                    json::object([
                        ("PCIeType", Value::from(generation)),
                        ("MaxPCIeType", Value::from("Gen5")),
                        ("LanesInUse", Value::Int(i64::from(link_state.width))),
                        ("MaxLanes", Value::Int(i64::from(slot.max_width))),
                    ]),
                ));
                body.push(("Status", status("Enabled", "OK")));
            } else {
                body.push(("Status", json::object([("State", Value::from("Absent"))])));
            }
            tree.insert(&path, &json::object(body));
            members.push(link(&path));
        }
        tree.insert(
            &pcie,
            &collection(&pcie, "PCIeDeviceCollection", "PCIe devices", members),
        );

        // Drives.
        let mut members = Vec::new();
        let mut worst_drives = "OK";
        let bays = model::SLOTS.iter().filter(|s| s.kind == CardKind::Nvme);
        for (i, (slot, d)) in bays.zip(&self.drives).enumerate() {
            let path = format!("{drives}/Drive{}", i + 1);
            worst_drives = worse(worst_drives, d.health);
            tree.insert(
                &path,
                &json::object([
                    ("@odata.id", Value::from(path.as_str())),
                    ("@odata.type", Value::from("#Drive.v1_22_0.Drive")),
                    ("Id", Value::from(format!("Drive{}", i + 1))),
                    ("Name", Value::from(format!("NVMe drive in {}", slot.label))),
                    ("Protocol", Value::from("NVMe")),
                    ("MediaType", Value::from("SSD")),
                    (
                        "PredictedMediaLifeLeftPercent",
                        Value::Int(100 - i64::from(d.used.min(100))),
                    ),
                    (
                        "PhysicalLocation",
                        json::object([(
                            "PartLocation",
                            json::object([("ServiceLabel", Value::from(slot.label))]),
                        )]),
                    ),
                    ("Status", status("Enabled", d.health)),
                ]),
            );
            members.push(link(&path));
        }
        tree.insert(
            &drives,
            &collection(&drives, "DriveCollection", "Drives", members),
        );

        let chassis_rollup = [worst_fans, worst_power, worst_drives]
            .into_iter()
            .fold("OK", worse);
        tree.insert(
            &chassis,
            &json::object([
                ("@odata.id", Value::from(chassis.as_str())),
                ("@odata.type", Value::from("#Chassis.v1_29_0.Chassis")),
                ("Id", Value::from(n.as_str())),
                ("Name", Value::from(format!("{n} chassis"))),
                ("ChassisType", Value::from("RackMount")),
                ("ThermalSubsystem", link(&thermal)),
                ("PowerSubsystem", link(&power)),
                ("PCIeDevices", link(&pcie)),
                ("Drives", link(&drives)),
                (
                    "Links",
                    json::object([("ComputerSystems", Value::Array(vec![link(&system)]))]),
                ),
                ("Status", rollup("OK", chassis_rollup)),
            ]),
        );
        tree.insert(
            &chassis_list,
            &collection(
                &chassis_list,
                "ChassisCollection",
                "Chassis",
                vec![link(&chassis)],
            ),
        );
        tree.insert(
            &system,
            &json::object([
                ("@odata.id", Value::from(system.as_str())),
                (
                    "@odata.type",
                    Value::from("#ComputerSystem.v1_29_0.ComputerSystem"),
                ),
                ("Id", Value::from(n.as_str())),
                ("Name", Value::from(n.as_str())),
                ("PowerState", Value::from("On")),
                ("BiosVersion", Value::from(self.firmware[0].as_str())),
                ("Memory", link(&memory)),
                (
                    "Links",
                    json::object([("Chassis", Value::Array(vec![link(&chassis)]))]),
                ),
                ("Status", rollup("OK", worst_memory)),
            ]),
        );
        tree.insert(
            &systems,
            &collection(
                &systems,
                "ComputerSystemCollection",
                "Computer systems",
                vec![link(&system)],
            ),
        );

        // The BMC and its SEL as a log service.
        let mut members = Vec::new();
        let mut sorted = self.sel.clone();
        sorted.sort_by_key(|e| match e {
            SelEntry::System { at, .. } | SelEntry::Oem { at, .. } => *at,
        });
        for (i, entry) in sorted.iter().enumerate() {
            let id = 0x0100 + i;
            let path = format!("{entries}/{id}");
            let mut body = vec![
                ("@odata.id", Value::from(path.as_str())),
                ("@odata.type", Value::from("#LogEntry.v1_22_0.LogEntry")),
                ("Id", Value::from(id.to_string())),
                ("Name", Value::from(format!("SEL record {id:04X}h"))),
            ];
            match entry {
                SelEntry::System {
                    at,
                    sensor,
                    dir_type,
                    ..
                } => {
                    body.push(("EntryType", Value::from("SEL")));
                    body.push((
                        "Severity",
                        Value::from(if *dir_type & 0x80 == 0 {
                            "Warning"
                        } else {
                            "OK"
                        }),
                    ));
                    body.push(("Created", Value::from(iso_time(*at))));
                    body.push(("SensorNumber", Value::Int(i64::from(*sensor))));
                }
                SelEntry::Oem { at, .. } => {
                    body.push(("EntryType", Value::from("Oem")));
                    body.push(("Severity", Value::from("OK")));
                    body.push(("Created", Value::from(iso_time(*at))));
                }
            }
            tree.insert(&path, &json::object(body));
            members.push(link(&path));
        }
        // The SEL's entries come a page at a time (DSP0266 7.2.2): each
        // page holds up to SEL_PAGE members and, but for the last, a
        // `Members@odata.nextLink` to the next. Every page answers with
        // the collection's own `@odata.id` and the full count.
        let count = members.len();
        let pages: Vec<Vec<Value>> = if members.is_empty() {
            vec![Vec::new()]
        } else {
            members.chunks(SEL_PAGE).map(<[Value]>::to_vec).collect()
        };
        let last = pages.len() - 1;
        for (k, page) in pages.into_iter().enumerate() {
            let path = if k == 0 {
                entries.clone()
            } else {
                format!("{entries}?$skip={}", k * SEL_PAGE)
            };
            let mut body = vec![
                ("@odata.id", Value::from(entries.as_str())),
                (
                    "@odata.type",
                    Value::from("#LogEntryCollection.LogEntryCollection"),
                ),
                ("Name", Value::from("SEL entries")),
                ("Members@odata.count", Value::Int(count as i64)),
                ("Members", Value::Array(page)),
            ];
            if k < last {
                let next = format!("{entries}?$skip={}", (k + 1) * SEL_PAGE);
                body.push(("Members@odata.nextLink", Value::from(next)));
            }
            tree.insert(&path, &json::object(body));
        }
        tree.insert(
            &sel,
            &json::object([
                ("@odata.id", Value::from(sel.as_str())),
                ("@odata.type", Value::from("#LogService.v1_9_0.LogService")),
                ("Id", Value::from("SEL")),
                ("Name", Value::from("IPMI system event log")),
                ("Entries", link(&entries)),
            ]),
        );
        tree.insert(
            &logs,
            &collection(
                &logs,
                "LogServiceCollection",
                "Log services",
                vec![link(&sel)],
            ),
        );
        tree.insert(
            &bmc,
            &json::object([
                ("@odata.id", Value::from(bmc.as_str())),
                ("@odata.type", Value::from("#Manager.v1_25_0.Manager")),
                ("Id", Value::from("bmc")),
                ("Name", Value::from("BMC")),
                ("ManagerType", Value::from("BMC")),
                ("FirmwareVersion", Value::from(self.firmware[1].as_str())),
                ("LogServices", link(&logs)),
                ("Status", status("Enabled", "OK")),
            ]),
        );
        tree.insert(
            &managers,
            &collection(&managers, "ManagerCollection", "Managers", vec![link(&bmc)]),
        );

        // Firmware.
        let mut members = Vec::new();
        for (component, version) in model::FIRMWARE.iter().zip(&self.firmware) {
            let path = format!("{inventory}/{component}");
            tree.insert(
                &path,
                &json::object([
                    ("@odata.id", Value::from(path.as_str())),
                    (
                        "@odata.type",
                        Value::from("#SoftwareInventory.v1_15_0.SoftwareInventory"),
                    ),
                    ("Id", Value::from(*component)),
                    ("Name", Value::from(format!("{component} firmware"))),
                    ("Version", Value::from(version.as_str())),
                    ("Updateable", Value::Bool(true)),
                ]),
            );
            members.push(link(&path));
        }
        tree.insert(
            &inventory,
            &collection(
                &inventory,
                "SoftwareInventoryCollection",
                "Firmware",
                members,
            ),
        );
        tree.insert(
            &update,
            &json::object([
                ("@odata.id", Value::from(update.as_str())),
                (
                    "@odata.type",
                    Value::from("#UpdateService.v1_17_1.UpdateService"),
                ),
                ("Id", Value::from("UpdateService")),
                ("Name", Value::from("Update service")),
                ("FirmwareInventory", link(&inventory)),
            ]),
        );
        tree.insert(
            &sessions,
            &collection(&sessions, "SessionCollection", "Sessions", Vec::new()),
        );
        tree.insert(
            &sessions_service,
            &json::object([
                ("@odata.id", Value::from(sessions_service.as_str())),
                (
                    "@odata.type",
                    Value::from("#SessionService.v1_2_0.SessionService"),
                ),
                ("Id", Value::from("SessionService")),
                ("Name", Value::from("Session service")),
                ("SessionTimeout", Value::Int(600)),
                ("Sessions", link(&sessions)),
            ]),
        );
        tree
    }
}

// ----------------------------------------------------------------------
// Helpers shared with the planter.

/// How this server's driver writes the GPU's address in an Xid line:
/// NVIDIA's pages show it both bare and after `PCI:`, so half the fleet
/// writes one form and half the other.
pub(crate) fn xid_prefix(index: usize) -> &'static str {
    if index.is_multiple_of(2) { "PCI:" } else { "" }
}

/// The root port above a slot, which the kernel names as the device that
/// limits a downtrained link: on the model, device 01h, function 0, on
/// the bus below the slot's.
pub(crate) fn root_port(address: &str) -> String {
    let bus = u8::from_str_radix(&address[5..7], 16).unwrap_or(1);
    format!("0000:{:02x}:01.0", bus.wrapping_sub(1))
}

/// The inlet's upper non-critical threshold, raw: 35 degrees C.
pub(crate) const INLET_UNC: u8 = 74;

/// The raw byte for `c` degrees C on the model's temperature sensors.
pub(crate) fn temp_raw(c: u8) -> u8 {
    c.saturating_mul(2).saturating_add(4)
}

/// The channel's letter: 0 is A.
pub(crate) fn letter(channel: u8) -> char {
    char::from(b'A' + channel)
}

/// The silkscreen name of (socket, channel, slot).
pub(crate) fn locator((socket, channel, slot): (u8, u8, u8)) -> String {
    format!("CPU{socket}_DIMM_{}{slot}", letter(channel))
}

/// The name of the slot beside this one on the same channel.
pub(crate) fn neighbour((socket, channel, slot): (u8, u8, u8)) -> String {
    locator((socket, channel, 3 - slot))
}

/// One of the DIMM's two ranks, as the driver numbers them: rows 0 and 1
/// are slot 1, rows 2 and 3 slot 2.
pub(crate) fn csrow_of((_, _, slot): (u8, u8, u8), rng: &mut Rng) -> u8 {
    (slot - 1) * 2 + rng.below(2) as u8
}

pub(crate) fn random_dimm(rng: &mut Rng) -> (u8, u8, u8) {
    (
        rng.range(1, 2) as u8,
        rng.below(u64::from(model::CHANNELS)) as u8,
        rng.range(1, 2) as u8,
    )
}

/// The worse of two Health values.
fn worse<'a>(a: &'a str, b: &'a str) -> &'a str {
    let rank = |h: &str| match h {
        "Critical" => 2,
        "Warning" => 1,
        _ => 0,
    };
    if rank(b) > rank(a) { b } else { a }
}

fn link(path: &str) -> Value {
    json::object([("@odata.id", Value::from(path))])
}

fn status(state: &str, health: &str) -> Value {
    json::object([
        ("State", Value::from(state)),
        ("Health", Value::from(health)),
    ])
}

fn rollup(health: &str, rollup: &str) -> Value {
    json::object([
        ("State", Value::from("Enabled")),
        ("Health", Value::from(health)),
        ("HealthRollup", Value::from(rollup)),
    ])
}

fn collection(path: &str, kind: &str, name: &str, members: Vec<Value>) -> Value {
    json::object([
        ("@odata.id", Value::from(path)),
        ("@odata.type", Value::from(format!("#{kind}.{kind}"))),
        ("Name", Value::from(name)),
        ("Members@odata.count", Value::Int(members.len() as i64)),
        ("Members", Value::Array(members)),
    ])
}

/// An SMBIOS structure: header, formatted area after it, string-set.
pub fn structure(kind: u8, handle: u16, formatted: &[u8], strings: &[&str]) -> Vec<u8> {
    let mut out = vec![kind, (formatted.len() + 4) as u8];
    out.extend_from_slice(&handle.to_le_bytes());
    out.extend_from_slice(formatted);
    if strings.is_empty() {
        out.extend_from_slice(&[0, 0]);
    } else {
        for s in strings {
            out.extend_from_slice(s.as_bytes());
            out.push(0);
        }
        out.push(0);
    }
    out
}

/// A sensor's conversion factors.
#[derive(Clone, Copy, Debug)]
pub struct Factors {
    pub m: i16,
    pub b: i16,
    pub b_exp: i8,
    pub r_exp: i8,
}

/// A linear, unsigned full sensor record (type 01h) for a threshold
/// sensor, with thresholds in the order upper non-recoverable, upper
/// critical, upper non-critical, lower non-recoverable, lower critical,
/// lower non-critical. Its record ID is left zero.
pub fn full_sensor(
    number: u8,
    sensor_type: u8,
    unit: u8,
    f: Factors,
    thresholds: [Option<u8>; 6],
    name: &str,
) -> Vec<u8> {
    let mut r = vec![0u8; 48];
    r[2] = 0x51; // SDR version
    r[3] = 0x01; // full sensor record
    r[5] = 0x20; // owner: the BMC
    r[7] = number;
    r[8] = 0x07; // entity: system board
    r[9] = 0x01;
    r[10] = 0x7F;
    r[11] = 0x68;
    r[12] = sensor_type;
    r[13] = 0x01; // threshold event/reading type
    // Bytes 18 and 19: the readable and settable threshold masks, bit 0
    // lnc, 1 lcr, 2 lnr, 3 unc, 4 ucr, 5 unr. The model's BMC lets an
    // operator set only the non-critical thresholds, so the two differ:
    // which thresholds the record holds is the readable mask's to say.
    let order = [5, 4, 3, 2, 1, 0];
    let mut mask = 0u8;
    for (i, t) in thresholds.iter().enumerate() {
        if t.is_some() {
            mask |= 1 << order[i];
        }
    }
    r[18] = mask;
    r[19] = mask & 0b0000_1001;
    r[20] = 0x00; // unsigned, no rate, no modifier
    r[21] = unit;
    r[23] = 0x00; // linear
    let m = (f.m as u16) & 0x3FF;
    r[24] = (m & 0xFF) as u8;
    r[25] = ((m >> 8) as u8) << 6;
    let b = (f.b as u16) & 0x3FF;
    r[26] = (b & 0xFF) as u8;
    r[27] = ((b >> 8) as u8) << 6;
    r[28] = 0;
    r[29] = (((f.r_exp as u8) & 0x0F) << 4) | ((f.b_exp as u8) & 0x0F);
    r[34] = 0xFF;
    for (i, t) in thresholds.iter().enumerate() {
        r[36 + i] = t.unwrap_or(0);
    }
    r[47] = 0xC0 | name.len() as u8;
    r.extend_from_slice(name.as_bytes());
    r[4] = (r.len() - 5) as u8;
    r
}

/// A SEL time stamp as an ISO 8601 date and time in UTC.
pub fn iso_time(secs: u32) -> String {
    let days = i64::from(secs / 86_400);
    let rem = secs % 86_400;
    // Howard Hinnant's days-to-civil.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fleet_is_the_same_for_the_same_seed() {
        let a = Fleet::generate(5);
        let b = Fleet::generate(5);
        assert_eq!(a.servers.len(), SERVERS);
        for (x, y) in a.servers.iter().zip(&b.servers) {
            assert_eq!(x.dmi_table, y.dmi_table);
            assert_eq!(x.kernel_log, y.kernel_log);
            assert_eq!(x.sel, y.sel);
            assert_eq!(x.redfish.paths(), y.redfish.paths());
        }
        assert_eq!(a.planted(), b.planted());
        assert_eq!(a.planted().len(), 7);
    }

    #[test]
    fn the_entry_point_sums_to_zero_and_every_link_resolves() {
        let fleet = Fleet::generate(1);
        for server in &fleet.servers {
            let sum = server
                .smbios_entry_point
                .iter()
                .fold(0u8, |s, b| s.wrapping_add(*b));
            assert_eq!(sum, 0);
            assert_eq!(server.sel.len() % 16, 0);
            for page in &server.nvme {
                assert_eq!(page.page.len(), 512);
            }
            let tree = &server.redfish;
            for path in tree.paths() {
                let body = tree.resource(&path).expect("every resource is JSON");
                // A later page of a collection answers with the
                // collection's own path.
                let own = path.split('?').next().unwrap_or(&path);
                assert_eq!(body.get("@odata.id").and_then(Value::as_str), Some(own));
                let text = body.to_json();
                for key in ["\"@odata.id\":\"", "\"Members@odata.nextLink\":\""] {
                    for piece in text.split(key).skip(1) {
                        let target = &piece[..piece.find('"').unwrap()];
                        assert!(tree.resource(target).is_some(), "{target} is not served");
                    }
                }
            }
        }
    }

    #[test]
    fn iso_time_matches_the_lesson() {
        assert_eq!(iso_time(1_796_893_200), "2026-12-10T09:00:00Z");
        assert_eq!(iso_time(0), "1970-01-01T00:00:00Z");
    }
}
