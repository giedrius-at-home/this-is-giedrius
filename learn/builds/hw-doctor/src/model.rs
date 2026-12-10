//! GIVEN: the model server's manual. You do not write this module.
//!
//! The course's running example is a cluster of GPU nodes, each the same
//! **model server** (the course's, not a product): two sockets of 12
//! DDR5-6400 memory channels with two DIMM slots a channel, four 700 W
//! GPUs, four 400 Gb/s NICs, four NVMe drives, four 2.6 kW power supplies
//! (PSU1 and PSU2 on feed A, PSU3 and PSU4 on feed B, so that either feed
//! alone carries the node: N+N), six fans, and a BMC. This module is what
//! a vendor's manual would tell you about it: where each slot is, which
//! PCI address each card answers at, and which sensor number the BMC
//! gives each sensor. Every name and number here is the model's.
//!
//! The board's silkscreen names each DIMM slot `CPU<socket>_DIMM_<letter><slot>`:
//! socket 1 or 2, channel letter `A` (channel 0) to `L` (channel 11),
//! slot 1 or 2 on its channel. The SMBIOS type 17 records repeat these
//! names as their Device Locators, and the Bank Locator of each is
//! `P<socket − 1>_CHANNEL_<letter>`.

/// Processor sockets.
pub const SOCKETS: u8 = 2;
/// Memory channels a socket.
pub const CHANNELS: u8 = 12;
/// DIMM slots a channel.
pub const SLOTS_PER_CHANNEL: u8 = 2;
/// Fans, `Fan1` to `Fan6`.
pub const FANS: u8 = 6;
/// Power supplies, `PSU1` to `PSU4`.
pub const PSUS: u8 = 4;

/// What sits in a PCIe slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardKind {
    Gpu,
    Nic,
    Nvme,
}

/// One PCIe slot of the board and the device it holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    /// The label printed beside the slot or bay.
    pub label: &'static str,
    /// The PCI address of the device in it (domain:bus:device.function).
    pub address: &'static str,
    pub kind: CardKind,
    /// What the device can do: `max_link_speed` and `max_link_width`.
    pub max_speed: &'static str,
    pub max_width: u8,
}

const fn slot(label: &'static str, address: &'static str, kind: CardKind, max_width: u8) -> Slot {
    Slot {
        label,
        address,
        kind,
        max_speed: "32.0 GT/s PCIe",
        max_width,
    }
}

/// Every PCIe device of the model server, all Gen 5 (32 GT/s): the GPUs
/// and NICs x16, the drives x4.
pub const SLOTS: [Slot; 12] = [
    slot("GPU1", "0000:1b:00.0", CardKind::Gpu, 16),
    slot("GPU2", "0000:3d:00.0", CardKind::Gpu, 16),
    slot("GPU3", "0000:9c:00.0", CardKind::Gpu, 16),
    slot("GPU4", "0000:bc:00.0", CardKind::Gpu, 16),
    slot("NIC1", "0000:2a:00.0", CardKind::Nic, 16),
    slot("NIC2", "0000:4b:00.0", CardKind::Nic, 16),
    slot("NIC3", "0000:aa:00.0", CardKind::Nic, 16),
    slot("NIC4", "0000:cb:00.0", CardKind::Nic, 16),
    slot("Bay 1", "0000:61:00.0", CardKind::Nvme, 4),
    slot("Bay 2", "0000:62:00.0", CardKind::Nvme, 4),
    slot("Bay 3", "0000:e1:00.0", CardKind::Nvme, 4),
    slot("Bay 4", "0000:e2:00.0", CardKind::Nvme, 4),
];

/// The slot whose device answers at `address`. The address may be given
/// with or without its function (`0000:9c:00.0` or `0000:9c:00`, as an
/// Xid line gives it) and in either case of hex digit.
pub fn slot_at(address: &str) -> Option<&'static Slot> {
    let address = address.to_ascii_lowercase();
    SLOTS
        .iter()
        .find(|s| s.address == address || s.address.strip_suffix(".0") == Some(address.as_str()))
}

/// The slot with this label.
pub fn slot_named(label: &str) -> Option<&'static Slot> {
    SLOTS.iter().find(|s| s.label == label)
}

/// The BMC's sensor numbers (the SDR's and the SEL's).
pub const INLET_SENSOR: u8 = 0x30;
pub const EXHAUST_SENSOR: u8 = 0x31;
/// The 12 V rail.
pub const RAIL_SENSOR: u8 = 0x60;

/// The sensor number of `FanN` (N from 1): `41h` to `46h`.
pub fn fan_sensor(n: u8) -> u8 {
    0x40 + n
}

/// The sensor number of `PSUN Status` (N from 1): `51h` to `54h`.
pub fn psu_sensor(n: u8) -> u8 {
    0x50 + n
}

/// The firmware components the BMC's inventory lists, by `Id`.
pub const FIRMWARE: [&str; 4] = ["BIOS", "BMC", "NIC", "NVMe"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots_are_found_by_address_and_label() {
        assert_eq!(slot_at("0000:9c:00").unwrap().label, "GPU3");
        assert_eq!(slot_at("0000:9C:00.0").unwrap().label, "GPU3");
        assert_eq!(slot_named("Bay 2").unwrap().max_width, 4);
        assert!(slot_at("0000:00:01.0").is_none());
        assert_eq!(fan_sensor(4), 0x44);
        assert_eq!(psu_sensor(3), 0x53);
    }
}
