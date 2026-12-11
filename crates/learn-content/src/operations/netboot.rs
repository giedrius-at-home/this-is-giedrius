//! Lesson 1: booting over the network.
//!
//! Its figures: one DHCP exchange on a home network (a PXE client, a
//! phone, the router and a laptop running dnsmasq) stepped packet by
//! packet; a boot file sent by TFTP block by block beside the same file
//! over HTTP; the chain from firmware to a root file system as a state
//! machine driven by the DHCP answers you pick; and a thousand nodes
//! resumed by Slurm against one image server.
//!
//! Rules and values are from RFC 2131, 2132, 1350, 2348, 7440 and 4578
//! (with erratum 4624), IANA's Processor Architecture Types registry,
//! Intel's PXE Specification 2.1 (20 September 1999), the source of
//! dnsmasq at tag v2.92 (`src/rfc2131.c`, `src/tftp.c`, `src/config.h`)
//! and its man page as Ubuntu 26.04 packages it (2.92-1ubuntu0.5), the
//! EDK II source at tag `edk2-stable202611` (`NetworkPkg/UefiPxeBcDxe`,
//! `Dhcp4Dxe`, `Mtftp4Dxe`, `HttpBootDxe`, `MdePkg/Include/Protocol/
//! PxeBaseCode.h`), iPXE's documentation (ipxe.org) for v2.0.0, QEMU's
//! `qemu-options.hx` at tag v11.1.4, Warewulf's v4.7.x documentation and
//! `slurm.conf` and `scontrol` of Slurm 26.11, all read on 9 December
//! 2026. Nothing of DHCP, TFTP or iPXE ran on the machine this was
//! written on, and no DHCP server ran anywhere: the figures run those
//! rules as models.

use std::collections::VecDeque;
use std::fmt::Write as _;

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, grouped, pick, slider, toggle};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![netboot()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "pxe-dora" => Box::new(Dora::new(spec)),
        "pxe-tftp" => Box::new(Tftp::new(spec)),
        "pxe-chain" => Box::new(Chain::new(spec)),
        "pxe-scale" => Box::new(Scale::new(spec)),
        _ => return None,
    })
}

// What the figures share.

/// Whether `want` names the switch's state ("1" or "0").
fn flag(want: &str, have: bool) -> bool {
    matches!(want, "0" | "1") && (want == "1") == have
}

/// A count with thin spaces between its thousands.
fn num(n: u64) -> String {
    grouped(u128::from(n))
}

/// Seconds as people say them: "0.72 s", "69 s", "3 min 36 s".
fn secs(t: f64) -> String {
    if t < 0.1 {
        format!("{:.0} ms", t * 1000.0)
    } else if t < 10.0 {
        format!("{t:.2} s")
    } else if t < 120.0 {
        format!("{t:.0} s")
    } else if t < 7200.0 {
        let whole = t.round();
        format!("{:.0} min {:.0} s", (whole / 60.0).floor(), whole % 60.0)
    } else {
        format!("{:.1} h", t / 3600.0)
    }
}

// The numbers of the text.

/// The value of DHCP option 93 an x86 client sends: 0 for a BIOS PC, 7
/// for x86-64 UEFI (`EFI_PXE_CLIENT_SYSTEM_ARCHITECTURE` for `MDE_CPU_X64`
/// in EDK II, IANA's "x64 UEFI"; RFC 4578's table says 9, which its
/// verified erratum 4624 swaps).
fn arch(uefi: bool) -> u16 {
    if uefi { 7 } else { 0 }
}

/// The PXE client's option 60. EDK II fills its `DEFAULT_CLASS_ID_DATA`,
/// "PXEClient:Arch:xxxxx:UNDI:003000", with the architecture; for a BIOS
/// ROM the UNDI version 2.1 is the model's reading of PXE 2.1.
fn class_id(uefi: bool) -> String {
    if uefi {
        format!("PXEClient:Arch:{:05}:UNDI:003000", arch(true))
    } else {
        format!("PXEClient:Arch:{:05}:UNDI:002001", arch(false))
    }
}

/// The bytes of a TFTP read request (RFC 1350 section 5, with RFC 2347's
/// options after the mode): opcode 1, the file name and the mode, each
/// ended by a zero byte, then each option and its value the same way.
fn rrq(file: &str, options: &[(&str, &str)]) -> Vec<u8> {
    let mut out = vec![0, 1];
    for text in [file, "octet"]
        .into_iter()
        .chain(options.iter().flat_map(|(k, v)| [*k, *v]))
    {
        out.extend(text.as_bytes());
        out.push(0);
    }
    out
}

/// The line rate of the cable in the TFTP figure, bits a second.
const LINK: f64 = 1e9;
/// What a 1 500-byte IP fragment can carry after its 20-byte header.
const FRAGMENT: u64 = 1480;
/// Ethernet's header, FCS, preamble and gap around each IP packet.
const WIRE: u64 = 38;
/// dnsmasq 2.92's first retransmission: `timeout` (2 s by default) plus
/// `1 << (backoff / 2)` with backoff 0, in `src/tftp.c`.
const RETRANSMIT: f64 = 3.0;
/// The block size dnsmasq grants at most on an IPv4 link of MTU 1 500:
/// "32 bytes for IP, UDP and TFTP headers" less than the MTU.
const DNSMASQ_BLKSIZE: u64 = 1500 - 32;

/// DATA packets a TFTP transfer of `size` bytes in blocks of `blk` sends.
/// A block shorter than `blk` ends a transfer (RFC 1350), so a size that
/// is a whole number of blocks needs one more, empty, packet.
fn tftp_packets(size: u64, blk: u64) -> u64 {
    size / blk + 1
}

/// IPv4 fragments one DATA packet of `blk` bytes becomes: 4 bytes of TFTP
/// and 8 of UDP are added, and each fragment carries at most 1 480.
fn fragments(blk: u64) -> u64 {
    (blk + 12).div_ceil(FRAGMENT)
}

/// Seconds one DATA packet of `blk` bytes takes on the wire.
#[allow(clippy::cast_precision_loss)]
fn on_wire(blk: u64) -> f64 {
    let frags = fragments(blk);
    let bytes = blk + 12 + frags * (20 + WIRE);
    bytes as f64 * 8.0 / LINK
}

/// Expected seconds for a TFTP transfer: rounds of `window` blocks, each
/// a round trip plus the blocks' time on the wire; a round that loses a
/// packet (each fragment and the ACK lost with chance `loss`) waits
/// [`RETRANSMIT`] and is sent again.
#[allow(clippy::cast_precision_loss)]
fn tftp_time(size: u64, blk: u64, rtt: f64, loss: f64, window: u64) -> f64 {
    let rounds = tftp_packets(size, blk).div_ceil(window);
    let frames = fragments(blk) * window + 1;
    let ok = (1.0 - loss).powi(i32::try_from(frames).unwrap_or(i32::MAX));
    let each = rtt + window as f64 * on_wire(blk) + RETRANSMIT * (1.0 - ok) / ok;
    rounds as f64 * each
}

/// TCP's segment and initial window, as the networks course used them:
/// an MSS of 1 448 bytes with timestamps, 10 segments (Linux's
/// `TCP_INIT_CWND`).
const MSS: f64 = 1448.0;
const IW: f64 = 10.0;

/// The data rate TCP can reach, bits a second: the line's share that is
/// data (1 448 of 1 538 bytes of line time), or below it the Mathis model
/// with loss.
fn tcp_cap(rtt: f64, loss: f64, link: f64) -> f64 {
    let line = link * 1448.0 / 1538.0;
    if loss > 0.0 {
        line.min(MSS * 8.0 / rtt * 1.5_f64.sqrt() / loss.sqrt())
    } else {
        line
    }
}

/// Seconds to fetch `size` bytes over HTTP: one round trip to connect, one
/// for the request, then slow start from [`IW`] doubling each round trip
/// until a flight fills the rate, then the rest at that rate.
#[allow(clippy::cast_precision_loss)]
fn http_time(size: u64, rtt: f64, loss: f64) -> f64 {
    let cap = tcp_cap(rtt, loss, LINK);
    let mut left = size as f64;
    let mut t = 2.0 * rtt;
    let mut cwnd = IW;
    while left > 0.0 {
        let flight = cwnd * MSS;
        if flight * 8.0 / rtt >= cap {
            break;
        }
        left -= flight;
        t += rtt;
        cwnd *= 2.0;
    }
    if left > 0.0 {
        t += left * 8.0 / cap;
    }
    t
}

/// iPXE as the model's boot file: 1 MiB.
const IPXE: u64 = 1 << 20;
/// The model's kernel and initramfs: 100 MB.
const KERNEL: u64 = 100_000_000;

#[allow(clippy::too_many_lines)]
fn netboot() -> Lesson {
    let ms = 0.001;
    let t512 = tftp_time(IPXE, 512, ms, 0.0, 1);
    let t1024 = tftp_time(IPXE, 1024, ms, 0.0, 1);
    let t1468 = tftp_time(IPXE, 1468, ms, 0.0, 1);
    let t4096 = tftp_time(IPXE, 4096, ms, 0.0, 1);
    let k512 = tftp_time(KERNEL, 512, ms, 0.0, 1);
    let k1468 = tftp_time(KERNEL, 1468, ms, 0.0, 1);
    let k1468w = tftp_time(KERNEL, 1468, ms, 0.0, 4);
    let klossy = tftp_time(KERNEL, 1468, ms, 0.01, 1);
    let hk = http_time(KERNEL, ms, 0.0);
    let hlossy = http_time(KERNEL, ms, 0.01);
    let kpackets = tftp_packets(KERNEL, 1468);
    let request = rrq("ipxe.efi", &[("blksize", "1468"), ("windowsize", "4")]);
    let dump = hex_dump(&request);
    let (lo, hi) = rates_that_work(10, 500_000_000, 300);
    let at_default = boot_run(300, 10, 500_000_000, 300);
    let at_once = boot_run(1000, 10, 500_000_000, 300);
    let best = boot_run(150, 10, 500_000_000, 300);
    let least: f64 = 1000.0 * 500e6 * 8.0 / 10e9;
    Lesson::new("operations", "netboot", "Booting over the network", 30)
        .summary("Follow a node from power-on to a running kernel as the DHCP, TFTP and HTTP messages it exchanges, configure dnsmasq for full or proxy DHCP without breaking a home network, compute what a boot file costs by TFTP and by HTTP, break and fix iPXE's endless chain-load, and pace a thousand nodes against one image server.")
        .text(
            r#"
*Slurm from the inside: daemons and their state* ended with nodes that reboot and come back. Before slurmd can register, something has to put a kernel and a root file system on the node. A cluster of a thousand nodes does not install a thousand disks: each node asks the network for its operating system at every boot, and every node gets the same one. This lesson follows that conversation from power-on to a running kernel, message by message, as *Frames, packets, segments* followed the bytes of one TCP segment.

Your laptops already carry the machinery. `efibootmgr` lists the firmware's boot entries. On `laptopone` (Acer, Insyde firmware), run on 9 December 2026 (UTC) (the MAC address and the disk's GUID removed here):

```
$ efibootmgr
BootCurrent: 0004
Timeout: 0 seconds
BootOrder: 0004,2001,2002,2003
Boot0002* Network Boot-IPV4: xx-xx-xx-xx-xx-xx	PciRoot(0x0)/Pci(0x2,0x1)/Pci(0x0,0x0)/MAC(xxxxxxxxxxxx,0)/IPv4(0.0.0.0,0,DHCP,0.0.0.0,0.0.0.0,0.0.0.0)RC
Boot0003* Network Boot-IPV6: xx-xx-xx-xx-xx-xx	PciRoot(0x0)/Pci(0x2,0x1)/Pci(0x0,0x0)/MAC(xxxxxxxxxxxx,0)/IPv6([::],0,Static,[::],[::],64)RC
Boot0004* ubuntu	HD(1,GPT,…)/\EFI\ubuntu\shimx64.efi
Boot2001* EFI USB Device	RC
Boot2002* EFI DVD/CDROM	RC
Boot2003* EFI Network	RC
```

Each entry is a **device path**: Boot0002 says "the network card at this PCI address, with this MAC, over IPv4, address by DHCP". It is not in `BootOrder`, so the firmware boots Ubuntu (through `shimx64.efi`, a point this lesson returns to). On `laptopthree` (Lenovo) the list holds `Boot0020* PXE BOOT` and also `Boot0021* LENOVO CLOUD`, whose path ends in `Uri(https://download.lenovo.com/pccbbs/cdeploy/efi/boot.efi)`: a boot entry that is a web address, which is UEFI's **HTTP Boot**.
"#,
        )
        .text(
            r#"
**Two kinds of firmware.** A BIOS PC network-boots through a **PXE ROM** on the network card, by Intel's *Preboot Execution Environment (PXE) Specification* 2.1 (20 September 1999): it gets an address by DHCP, downloads a **network bootstrap program** (NBP) by TFTP to address `0:7C00h` and jumps to it; "The initial Network Bootstrap Program (NBP) size should not exceed 32KB." A UEFI machine has the network stack in the firmware itself (EDK II, the open implementation most vendors build on, has it in `NetworkPkg`): the card's driver, IPv4 and IPv6, DHCP, TFTP and an HTTP client. On these laptops `ethtool -i` leaves `expansion-rom-version` empty on all three wired ports, but that field is the driver's to fill and proves nothing: neither `r8169` nor `e1000e` sets it in Linux v7.0. On laptops with on-board ports the network boot code is normally part of the system firmware.

Every DHCP message a PXE client sends names what it is, in two options:

- **option 60**, the vendor class, `PXEClient:Arch:xxxxx:UNDI:yyyzzz`: "PXEClient", the architecture in five digits and the version of the card's UNDI driver interface (PXE 2.1, table 2-1);
- **option 93**, the client system architecture (RFC 4578), a 16-bit number, so a server can hand a BIOS PC and a UEFI one different files. IANA's registry: 0 "x86 BIOS", 6 "x86 UEFI", 7 "x64 UEFI", 10 and 11 the ARM UEFIs, 16 "x64 uefi boot from http".

The laptops' own clocks show what the firmware costs before any network boot. `systemd-analyze`, run on 9 December 2026 (UTC):

```
laptopone:   Startup finished in 5.116s (firmware) + 2.527s (loader) + 1.473s (kernel) + 7.909s (userspace) = 17.027s
laptoptwo:   Startup finished in 4.008s (firmware) + 2.797s (loader) + 1.602s (kernel) + 4.041s (userspace) = 12.450s
laptopthree: Startup finished in 8.115s (firmware) + 6.741s (loader) + 1.741s (kernel) + 2.879s (userspace) = 19.478s
```

`cat /sys/firmware/efi/fw_platform_size` prints `64` on all three: 64-bit UEFI firmware.
"#,
        )
        .choice(
            "arch",
            "`laptoptwo` is to boot from the network in UEFI mode. What value will its firmware put in DHCP option 93?",
            &["0", "7", "9", "16"],
            1,
            "7, \"x64 UEFI\" in IANA's registry, and the value EDK II compiles in for x86-64 (`EFI_PXE_CLIENT_SYSTEM_ARCHITECTURE 0x0007` in `PxeBaseCode.h`). Its option 60 then reads `PXEClient:Arch:00007:UNDI:003000` in EDK II's form.
\n9 is the tempting answer if you read RFC 4578 itself: its table lists \"7 EFI BC\" and \"9 EFI x86-64\". The RFC has a verified erratum (4624) that swaps them, noting that \"UEFI imeplementations use value 7 to report EFI x86-64, not value 9\", and IANA's registry has 7. A server matching 9 to hand out its x86-64 UEFI file serves nobody. 0 is what a BIOS PC sends, and 16 is what it sends for UEFI HTTP Boot, not PXE.",
        )
        .hint("The RFC's table and IANA's registry disagree on one pair of values. Which do real UEFI implementations follow?")
        .text(
            r#"
**DHCP, message by message** (RFC 2131). A client without an address broadcasts from UDP port 68 to port 67; servers answer to port 68. Each message is one layout (section 2): `op` (1 a request, 2 a reply), `htype`, `hlen`, `hops`, a 4-byte **xid** the client picks to match answers to its question, `secs`, `flags` (its top bit asks for broadcast answers), then four addresses, `ciaddr` (the client's, if it has one), **yiaddr** ("your" address: what the server offers), **siaddr** ("the address of the server to use in the next step of the client's bootstrap process") and `giaddr` (a relay's), the 16-byte `chaddr` (the MAC), the 64-byte `sname` and 128-byte **file** fields, the magic cookie 99.130.83.99, and options. Option **53** is the message type (RFC 2132): 1 DISCOVER, 2 OFFER, 3 REQUEST, 5 ACK. Option **54** names the server, **66** a TFTP server's name and **67** the boot file's.

1. The client broadcasts a **DISCOVER**.
2. Every server that hears it may answer with an **OFFER**.
3. "The client receives one or more DHCPOFFER messages from one or more servers" and "chooses one server from which to request configuration parameters"; section 4.4.1 gives as examples "the first DHCPOFFER message or the DHCPOFFER message from the previously used server". It broadcasts a **REQUEST** naming its choice in option 54, and "Those servers not selected by the DHCPREQUEST message use the message as notification that the client has declined that server's offer."
4. The chosen server confirms with an **ACK**, and the address is the client's for the lease time.

A client that hears nothing sends again after 4 s, then 8, doubling "up to a maximum of 64 seconds", each randomised by ±1 s. A PXE client is more patient than a phone: PXE 2.1 retries its DISCOVER at 4, 8, 16 and 32 s, and "If a DHCPOFFER is received without an Option #60 tag "PXEClient", DHCP Discover will be retried on the 4- and 8-second timeouts in an attempt to receive a PXE response". EDK II's UEFI client collects every offer until its first timeout (4 s, `mPxeDhcpTimeout` in `PxeBcDhcp4.c`), then ranks them: an offer with PXE options first, then one with an address together with a proxy's PXE offer, and so on down to an address-only offer with a boot file name.
"#,
        )
        .text(
            r#"
**Two servers on one segment.** Your home router is a DHCP server. Start dnsmasq on a laptop on the same network, and there are two. dnsmasq 2.92 (Ubuntu 26.04's `2.92-1ubuntu0.5`) can be a full DHCP server, handing out addresses and a boot file, written here for the isolated cable between `laptoptwo` (10.42.0.1) and `laptopone`, where no other DHCP server may run (the end of the lesson says how to check) (**not run**):

```
# /etc/dnsmasq.d/netboot.conf on laptoptwo (not run)
port=0                      # no DNS, only DHCP and TFTP
interface=enp2s0f1          # the cable to laptopone
bind-interfaces
dhcp-range=10.42.0.100,10.42.0.150,1h
enable-tftp
tftp-root=/srv/tftp
dhcp-match=set:efi64,option:client-arch,7
dhcp-boot=tag:efi64,ipxe.efi
dhcp-boot=tag:!efi64,undionly.kpxe
```

`dhcp-boot` puts the file name in option 67 if the client asked for it, in the `file` field otherwise, and `siaddr` is dnsmasq's own address (`src/rfc2131.c`); by default dnsmasq also gives itself as router (option 3), and as DNS server (option 6) only while its own DNS runs on port 53; with `port=0`, as here, it sends no DNS server at all. `dhcp-match` with `option:client-arch,7` sets the tag when 7 is in the list of architectures the client sends in option 93 (the man page's own example matches 6, 32-bit UEFI).

This configuration, and the proxy one below, hand out a plain `ipxe.efi`. That suits `laptopone`, where Secure Boot is off; with Secure Boot on, as on `laptoptwo`, the firmware must be given a signed shim first, and a plain `ipxe.efi` is refused.

Or it can be a **proxy DHCP** server, which PXE 2.1 defines: it answers only "messages that include DHCP Option #60 with the value of PXEClient", and in its answer "the client IP address field of the message must be null (0.0.0.0)". The man page: "another DHCP server on the network is responsible for allocating IP addresses, and dnsmasq simply provides the information given in --pxe-prompt and --pxe-service". On a home network of 192.168.1.0/24 (**not run**, and see the end of the lesson before you ever run it):

```
port=0                      # no DNS
interface=<house-if>        # the interface on the house network
bind-interfaces
dhcp-range=192.168.1.0,proxy
enable-tftp
tftp-root=/srv/tftp
pxe-service=x86PC,"Network boot",undionly.kpxe
pxe-service=x86-64_EFI,"Network boot",ipxe.efi
```

In the source, a proxy OFFER to a UEFI client (architecture 6 or more) carries `siaddr` set to dnsmasq, option 60 `PXEClient` and option 54, and no file: "Redirect EFI clients to port 4011". The client takes its address from the router, then asks dnsmasq again on UDP port **4011**, and the answer there names `ipxe.efi`. A BIOS client's proxy OFFER carries the PXE menu in option 43 instead. In proxy mode dnsmasq never hands out an address: it answers only a request with option 60 `PXEClient`, zeroes `yiaddr` and adds no lease, netmask, router or DNS server. The first three lines matter as much as the rest: without them dnsmasq would also start a DNS server, and offer TFTP, on every interface, a VPN's included.
"#,
        )
        .figure(
            fig("pxe-dora"),
            "A home network as a model: a PXE client being network-booted, a phone joining the Wi-Fi at the same moment, the router (192.168.1.1, handing out .100 and up) and `laptopthree` running dnsmasq (192.168.1.10; in full mode it hands out .200 and up). Press **Next packet**; the box shows the last packet's fields. Pick dnsmasq's mode (full with one boot file for all, full with the file chosen by option 93, or proxy, as configured above), the client's firmware, and whether the router answers before or after dnsmasq. The rules: dnsmasq 2.92's, from its source; the phone takes the first OFFER, as RFC 2131's example says; a UEFI client ranks the offers it has after 4 s by EDK II's order; a BIOS client waits 12 s for an offer with option 60 PXEClient and then, in this model, takes the one with a boot file, as EDK II does (PXE 2.1 does not say which). The addresses and the order of the answers are the model's.",
        )
        .goal(
            "phone",
            "Make the phone take its address from `laptopthree` instead of the router.",
            fig("pxe-dora"),
            "phone=laptop",
            "dnsmasq in either full mode, with the router answering after dnsmasq, then play the exchange to its end. The phone takes the first OFFER it hears, so it requests 192.168.1.202 from `laptopthree`, and its gateway (option 3) is 192.168.1.10, and it gets no DNS server: the figure's dnsmasq runs with `port=0`. Ubuntu does not forward packets by default (`net.ipv4.ip_forward` is 0), so the phone has Wi-Fi and no internet; a TV, a laptop or a visitor's phone that renews its lease while dnsmasq runs gets the same. That is how the house would notice, and why a full DHCP server belongs only on a network of its own.
\nThe PXE client is not affected by the order: whichever OFFER comes first, it waits and takes the one with a boot file. With the router first, the phone is lucky this time, not safe: which server answers first depends on load and on nothing you control.",
        )
        .hint("dnsmasq must answer the phone at all, and its answer must arrive first.")
        .goal(
            "proxyboot",
            "Boot the client with its right file, with a dnsmasq configuration under which the phone gets the router's address however late the router answers.",
            fig("pxe-dora"),
            "boots=1&safe=1",
            "Proxy mode, with either firmware and either timing. dnsmasq answers only the DISCOVER that carries option 60 `PXEClient`, so the phone never hears from it. The client gets two OFFERs: the router's, with an address (192.168.1.101) and no boot information, and dnsmasq's, with `yiaddr` 0.0.0.0, option 60 `PXEClient` and option 54. It requests its address from the router, then asks dnsmasq on port 4011, and the ACK there names `ipxe.efi` with `siaddr` 192.168.1.10 and `yiaddr` again 0.0.0.0. A BIOS client instead asks for the boot item it chose from the option 43 menu, and that boot-server reply names `undionly.kpxe` and copies the client's own address (192.168.1.101) into `yiaddr`.
\nWhat a proxy sets and leaves zero: it sets `op` 2, option 53, option 54, option 60 `PXEClient` and, for UEFI, `siaddr`; it leaves `yiaddr` 0.0.0.0 and sends no lease time, netmask, router or DNS server. Full mode with the file chosen by option 93 also boots both firmwares, but a full server answers the phone too, so it is not safe.",
        )
        .hint("Which mode never answers a client that does not say PXEClient?")
        .text(&format!(
            r#"
**TFTP** (RFC 1350) moves the boot file. The client sends a read request to UDP port 69; the server answers from a new port of its own (a "transfer identifier"), and the rest of the transfer uses that pair. The file comes in **DATA** packets, opcode 3, each a 2-byte block number and up to 512 bytes, and the client answers each with an **ACK**, opcode 4, naming the block: "the lock step acknowledgment guarantees that all older packets have been received." Block numbers "begin with one". "A data packet of less than 512 bytes signals termination of a transfer", so a file that is a whole number of blocks needs a last DATA packet with no data in it.

Extensions are options after the mode (RFC 2347): **blksize** (RFC 2348; "between "8" and "65464" octets", and the server's acknowledgement, OACK, may lower it but not raise it), **tsize** (RFC 2349: the file's size) and **windowsize** (RFC 7440: several blocks before an ACK). EDK II's PXE asks for a block size computed from the link's MTU and for a window of 4 (`PcdPxeTftpWindowSize`). The read request for `ipxe.efi` with a block size of 1 468 and a window of 4, as the model builds it:

```
{dump}
```

`00 01` is the read request, then `ipxe.efi`, a zero, `octet`, a zero, and each option and value with a zero after it.

dnsmasq 2.92's source grants a block size of at most the MTU less "32 bytes for IP, UDP and TFTP headers", 1 468 on a 1 500 link, and a window of at most 32 (`TFTP_MAX_WINDOW`). Its man page says only "the tsize and blksize extensions are supported"; the source and its changelog ("Add TFTP options windowsize (RFC 7440) and timeout (RFC 2349)") add both: here documentation and source disagree, and the source is what runs. A packet lost in either direction is noticed by a timer. dnsmasq resends its DATA 2 s plus 1 s after sending it (`timeout + (1<<(backoff/2))`); EDK II's client resends after 4 s, up to 6 times (`PXEBC_MTFTP_TIMEOUT`, `PXEBC_MTFTP_RETRIES`), the same 4 s and six tries that PXE 2.1 gives for opening a TFTP transfer. The first timer to fire is the server's 3 s. And the block number is 16 bits: a transfer of more than 65 535 blocks must let it wrap, which RFC 1350 does not define. dnsmasq's ACK handling unwraps it; not every client does. A 100 MB kernel and initramfs at 1 468 bytes a block is {} DATA packets.
"#,
            num(kpackets)
        ))
        .number(
            "blocks",
            "A 1 MiB boot file (1 048 576 bytes) is sent by plain RFC 1350 TFTP, 512 bytes a block. How many DATA packets does the server send, if none is lost?",
            2049.0,
            "",
            "2 049. 1 048 576 / 512 = 2 048 full blocks, and a full block never ends a transfer: the client knows the file has ended only when a DATA packet is shorter than 512 bytes. So block 2 049 carries 0 bytes. The tempting 2 048 is the number of blocks of data; the protocol needs one more packet.
\nIn lock step that is 2 049 round trips, each with its ACK: at 1 ms a round trip, just over 2 s for a file a 1 Gb/s link carries in about 8 ms. That ratio is the whole story of the next figure.",
        )
        .hint("What tells the client that the file has ended?")
        .figure(
            fig("pxe-tftp"),
            "One TFTP transfer as a model, beside the same file by HTTP. Pick the file, the block size, the network's round trip (1 ms is near the median of 0.74 ms that `ping` gave on the cable between `laptopone` and `laptoptwo` in the networks course; 0.2 ms, 10 ms and a loss of 1 % for a busy or faulty link are the model's) and whether the server grants a window of 4 blocks. Each round costs the round trip plus its blocks' time on a 1 Gb/s wire; a round that loses a fragment, a block or the ACK costs dnsmasq's first retransmission, 3 s, and is sent again: the figure shows the expected time. A block bigger than 1 468 bytes is cut into IP fragments, and losing any one loses the block; dnsmasq would grant at most 1 468 on this link, while the model grants what is asked. HTTP over TCP follows the networks course's model: a round trip to connect, one for the request, slow start from 10 segments of 1 448 bytes, then the line's data rate, or the Mathis rate under loss.",
        )
        .goal(
            "tftpfast",
            "At a 1 ms round trip with no loss, in plain lock step (no window), find a block size that loads the 1 MiB iPXE in under one second without IP fragmentation.",
            fig("pxe-tftp"),
            "file=ipxe&rtt=1&loss=0&window=1&frag=0&under=1",
            &format!(
                "1 468 bytes, which takes {} in 715 round trips; 1 428, RFC 2348's example, also fits one frame and takes {}. At 512 it takes {}, and 1 024 is not quite enough, {}: 1 025 packets of a round trip each. Lock step makes the round trip the unit of cost: the time is about (file ÷ block size) × RTT, and the bandwidth hardly enters.
\n4 096 is faster still ({}) but each block is 3 IP fragments: on a clean cable that works, on a lossy one every lost fragment costs the whole block a 3 s timeout, and many firewalls and some firmware drop fragments. 1 468 is the most that fits one 1 500-byte frame, which is why EDK II computes it from the MTU and why dnsmasq grants no more. A window of 4 divides the round trips by four instead, without fragments.",
                secs(t1468),
                secs(tftp_time(IPXE, 1428, ms, 0.0, 1)),
                secs(t512),
                secs(t1024),
                secs(t4096)
            ),
        )
        .hint("Each DATA packet costs one round trip. How many packets of each size make 1 MiB?")
        .about(
            "kernelsecs",
            "Now the 100 MB kernel and initramfs by TFTP at 1 468 bytes a block, lock step, 1 ms round trip, no loss, on the figure's 1 Gb/s wire. About how many seconds?",
            (k1468 * 10.0).round() / 10.0,
            1.0,
            "s",
            &format!(
                "About {:.0} s: {} DATA packets, each a round trip of 1 ms plus {:.1} µs on the wire, {:.4} ms in all. By HTTP the same file takes {}: TCP keeps hundreds of segments in flight, so after a few round trips of slow start the 1 Gb/s line sets the pace, not the round trip.
\nThe tempting answer is the line rate's 0.8 s, 100 MB at 1 Gb/s, which forgets that TFTP waits a round trip for every block. At 512 bytes it is {}, minutes. With a window of 4 it falls to {}. And with 1 % loss the timeouts dominate: about {} by TFTP, while TCP over the same link still takes {}. That is why sites send by TFTP only the small program that can speak HTTP, and everything else over HTTP.",
                k1468,
                num(kpackets),
                on_wire(1468) * 1e6,
                1.0 + on_wire(1468) * 1000.0,
                secs(hk),
                secs(k512),
                secs(k1468w),
                secs(klossy),
                secs(hlossy)
            ),
        )
        .with(fig("pxe-tftp").set("file", "kernel").set("blksize", "1468"))
        .hint("Packets times (round trip plus time on the wire).")
        .text(
            r#"
**iPXE** is that small program. Firmware's PXE speaks DHCP and TFTP and nothing else; iPXE, loaded as the NBP, speaks HTTP and HTTPS, DNS, iSCSI and more, and runs **scripts**. "An iPXE script is a plain text file starting with the magic line `#!ipxe` and containing a sequence of iPXE commands" (ipxe.org). A script that boots a kernel over HTTP, in the form of ipxe.org's `kernel` page (**not run**):

```
#!ipxe
dhcp
kernel http://10.42.0.1/vmlinuz root=/dev/nfs nfsroot=10.42.0.1:/srv/root ip=dhcp
initrd http://10.42.0.1/initrd.img
boot
```

`dhcp` configures the card again, this time in iPXE; `kernel` (the same command as `imgselect` and `imgload`) downloads an image and passes it the rest of the line as arguments; `initrd` adds the initramfs; `boot` runs it. `chain <url>` loads an image and boots it at once. iPXE v2.0.0 (6 March 2026) added "support for UEFI Secure Boot via a dedicated iPXE shim": `laptoptwo` has Secure Boot on (`mokutil --sb-state` printed `SecureBoot enabled`; the other two, `SecureBoot disabled`), and its firmware runs only signed programs, as Ubuntu's own `shimx64.efi` in the boot list is. With Secure Boot on, the firmware must be given the signed shim first; a plain `ipxe.efi` is refused.

**UEFI HTTP Boot** goes further: the firmware itself fetches a URL. "Version 2.5 of the UEFI specification introduces the UEFI HTTP Boot feature" (ipxe.org); in UEFI 2.10 it sits in chapter 24, whose title names network protocols, SNP, PXE, BIS and HTTP Boot (a title I saw only in a search result). Its DHCP says `HTTPClient` instead of `PXEClient` (EDK II's `HttpBootDhcp4.h`) and architecture 16; the answer must carry "the string HTTPClient as the vendor class identifier" and "an HTTP URI as the boot filename" (ipxe.org's UEFI HTTP note). That is `laptopthree`'s `LENOVO CLOUD` entry, with its URL already written in. The UEFI specification's own text was not reachable from here (uefi.org refused this machine), so this paragraph rests on EDK II's source and iPXE's note.
"#,
        )
        .text(
            r#"
**The endless chain-load.** The firmware DHCPs and gets `ipxe.efi`. iPXE starts, runs `dhcp` itself, and the same server gives the same answer: `ipxe.efi`. iPXE chain-loads it, which runs `dhcp`... ipxe.org: "you will be stuck in an infinite loop: PXE will load iPXE which will load iPXE which will load iPXE which will load iPXE…". The way out is to tell the two DHCP requests apart. iPXE sends option **175**, its own encapsulated options (and a user class, option 77, of "iPXE"), which firmware never sends. In dnsmasq:

```
dhcp-match=set:ipxe,175
dhcp-boot=tag:!ipxe,tag:efi64,ipxe.efi
dhcp-boot=tag:!ipxe,tag:!efi64,undionly.kpxe
dhcp-boot=tag:ipxe,http://10.42.0.1/boot.ipxe
```

The firmware gets iPXE; iPXE gets the script.

**The initramfs and root.** The kernel unpacks the initramfs into memory and runs its `/init`, whose one job is to find the real root file system and switch to it. Where root is comes from the kernel's command line: a disk (`root=UUID=…`, as the laptops' `/proc/cmdline` shows), NFS (`root=/dev/nfs nfsroot=[<server-ip>:]<root-dir>`, Linux v7.0's `nfsroot.rst`, with `ip=` to configure the network first), or no separate root at all: an image already in memory, which is what Warewulf does and the next lesson builds. A diskless node told `root=UUID=…` waits for a disk that will never appear and drops to a shell.
"#,
        )
        .figure(
            fig("pxe-chain"),
            "A diskless x86-64 UEFI node from power-on to a running system, as a state machine. Pick what the DHCP server answers (the same file to firmware and iPXE; iPXE first and the script only to a request with option 175; the script's URL to everyone; or the BIOS `undionly.kpxe` to everyone) and where the script's kernel line puts root, then press **Next step**. Each row is one stage and what it did. The model stops a chain-load after the third copy of iPXE; a real one goes on until someone pulls the power.",
        )
        .goal(
            "noroot",
            "Make the node load iPXE, its script, the kernel and the initramfs, and then fail to find its root file system.",
            fig("pxe-chain"),
            "state=noroot",
            "Pick the answer that matches option 175 and the root on a disk (`root=UUID=…`), and step to the end. The firmware gets `ipxe.efi` by TFTP; iPXE's own DHCP request carries option 175, so it gets the script's URL; the script loads kernel and initramfs over HTTP; the kernel starts, the initramfs looks for a disk with that UUID, and the node has no disk. Everything up to that line worked, which is what makes this failure confusing on a real console: the network boot succeeded, and the boot failed.
\nThe other ends: with the same answer for everyone, the endless loop; with the URL for everyone, the firmware's TFTP asks for a file named `http://…` and gets error 1, \"File not found\" (RFC 1350's error codes); with `undionly.kpxe`, a UEFI firmware is handed a BIOS program it cannot run. Root on NFS, or an image in memory, completes the boot.",
        )
        .hint("First get past the loop; then give the kernel a root it cannot have.")
        .word(
            "fixline",
            "The figure's loop came from a dnsmasq configuration with only `dhcp-boot=ipxe.efi`. Write the one dnsmasq line that sets a tag `ipxe` for requests coming from iPXE (the `dhcp-boot` lines that use the tag follow it).",
            &[
                "dhcp-match=set:ipxe,175",
                "--dhcp-match=set:ipxe,175",
                "dhcp-userclass=set:ipxe,iPXE",
                "--dhcp-userclass=set:ipxe,iPXE",
            ],
            "`dhcp-match=set:ipxe,175`. \"Without <value>, set <tag> if the client sends a DHCP option of the given number or name\" (dnsmasq's man page): iPXE sends option 175 and PXE firmware does not, so the tag marks exactly the second request. Then `dhcp-boot=tag:!ipxe,…` gives firmware the iPXE binary and `dhcp-boot=tag:ipxe,http://…/boot.ipxe` gives iPXE its script. `dhcp-userclass=set:ipxe,iPXE` is also accepted: it maps the user class iPXE sends, \"iPXE\", to the tag.
\nWrite the number bare: `option:175` is refused (\"bad dhcp-option\"), because after `option:` dnsmasq accepts only an option's name, and 175 has none in its table (`src/option.c`, `src/dhcp-common.c`).
\nMatching on option 60 cannot do it: iPXE also says `PXEClient` there, so both requests look the same. ISC dhcpd sites test `option user-class = \"iPXE\"` (ipxe.org's dhcpd page) for the same reason. Matching on option 93 tells BIOS from UEFI, not firmware from iPXE.",
        )
        .hint("Which option does iPXE send that firmware never does?")
        .text(
            r#"
**What goes wrong**, in the order you will meet it:

- **Two DHCP servers on one segment.** The first figure: a client takes the first acceptable OFFER, so a stray full server misconfigures every device that asks while it runs, phones included. On the house network, proxy mode only.
- **TFTP blocked.** A firewall that allows UDP 69 but not the server's reply from its new port stops the transfer after the read request. dnsmasq's `--tftp-single-port` keeps the whole transfer on port 69, "not strictly compliant with the RFCs".
- **A file for the wrong architecture**: the third figure's `undionly.kpxe` to a UEFI node, or a server matching option 93 against 9.
- **A stale image**: the node boots whatever the server holds, so a server that was not updated boots yesterday's kernel everywhere, silently. The next lesson keeps images under version control for that reason.

**What sites run.** Warewulf v4.7.2, by its provisioning and bootloader pages: the firmware's DHCP names a next server, the node fetches a bootloader (iPXE, the default, or GRUB) by TFTP, then kernel, image and overlays over HTTP from the Warewulf server; GRUB with shim, for Secure Boot, is switched on with `grubboot: true` and is a technology preview. OpenCHAMI's boot script service (`bss`, v1.32.4) hands each node its kernel, initrd and kernel arguments: the iPXE script made into a web service. xCAT's newest release is 2.20.0 (13 November 2026); its README says "xCAT is no longer sunsetted" and will be updated "while there is community and user demand", with Confluent recommended "as the long-term successor".
"#,
        )
        .text(
            r#"
**A thousand at once.** Rebooting nodes is a Slurm operation: `scontrol reboot` uses `RebootProgram`, and "A node will be marked DOWN if it doesn't reboot within ResumeTimeout". Power saving wakes powered-down nodes through `ResumeProgram`, and 26.11's `slurm.conf` defines two limits:

- `ResumeTimeout`: "Maximum time permitted (in seconds) between when a node resume request is issued and when the node is actually available for use. Nodes which fail to respond in this time frame will be marked DOWN". "The default value is 60 seconds."
- `ResumeRate`: "The rate at which nodes in power save mode are returned to normal operation by ResumeProgram", "to prevent power surges if a large number of nodes in power save mode are assigned work at the same time (e.g. a large job starts)." "The default value is 300 nodes per minute."

`ResumeRate` paces only power-saving resumes (in `src/slurmctld/power_save.c` its token bucket gates `ResumeProgram`, and the reboot path checks no rate). `scontrol reboot` of a thousand nodes issues them all at once, still timed against `ResumeTimeout`, so a site staggers reboots itself, in batches.

The second example of this course, a site of 1 000 GPU nodes (the model's, not a real one), runs nodes from an image held in memory, so every boot pulls the whole image from the image server. Whatever the order, that server has to send every byte: its link sets a floor under the time, and pacing decides who waits.
"#,
        )
        .about(
            "minutes",
            "1 000 nodes each fetch a 500 MB image from one server whose link runs at 10 Gb/s. Counting only the image at the line rate, ignoring headers, how many minutes at the least must that server spend sending?",
            (least / 60.0 * 100.0).round() / 100.0,
            0.05,
            "min",
            &format!(
                "1 000 × 500 MB = 500 GB = 4 × 10¹² bits; at 10¹⁰ bits a second that is {least:.0} s, {:.2} minutes. With TCP's headers (1 448 bytes of data in 1 538 of line time, *Frames, packets, segments*) it is {:.0} s.
\nNo pacing makes this shorter. What pacing changes is how the 400 s are shared: started together, 1 000 downloads each get 1/1 000 of the link and all finish at the end, every node waiting the whole time; started in a stream, each node gets a larger share for a shorter time. The tempting 0.8 minutes comes from forgetting the 8 bits in a byte.",
                least / 60.0,
                least * 1538.0 / 1448.0
            ),
        )
        .hint("Bytes to bits, then divide by the link's bits a second.")
        .figure(
            fig("pxe-scale"),
            "1 000 powered-down nodes resumed by Slurm for one large job, as a model. Slurm sends resume requests at `ResumeRate` nodes a minute, spread evenly (the model's reading). Each node then spends 64.7 s before its image (60 s of firmware start, the model's; EDK II's 4 s of DHCP; 0.72 s for iPXE by TFTP at 1 468 bytes a block in lock step, the model's choice, from the previous figure; with the window of 4 that EDK II asks for and dnsmasq grants it would be 0.19 s), downloads the image over HTTP with an equal share of the server's link (at most 10 Gb/s per node, and 1 448 of every 1 538 bytes are data), and 30 s later (the model's) slurmd registers. A node that takes longer than `ResumeTimeout` from its request is marked DOWN. The curves: requests sent, and nodes up; the dashed line is ten minutes.",
        )
        .goal(
            "stagger",
            "1 000 powered-down nodes are woken by Slurm's power saving for one large job. With a 10 Gb/s image server, a 500 MB image and `ResumeTimeout=300`, find a `ResumeRate` at which all 1 000 nodes come up, none marked DOWN, within ten minutes of the first request.",
            fig("pxe-scale"),
            "ok=1&link=10&image=500&timeout=300",
            &format!(
                "Any rate from {lo} to {hi} nodes a minute in the slider's steps of 25; at 150, the last node is up at {} and the slowest takes {} from its request. Faster, and the downloads pile up: at Slurm's default of 300 a minute, {} of 1 000 nodes miss the 300 s and are marked DOWN, and at 1 000 a minute, {}. Slower, and the last request goes out too late: at 100 a minute it leaves at 9 min 59 s.
\nThe server can send 1.25 GB/s less headers, about 2.35 nodes' images a second, 141 a minute: a rate around that keeps the number of downloads in flight small, so each one is quick. Above it the queue grows for the whole run and the late nodes share the link with hundreds of others. Slurm's default `ResumeTimeout` of 60 s cannot be met at all here: before and after its image each node already spends 94.7 s (64.7 + 30). Sites that network-boot raise it.",
                secs(best.last),
                secs(best.worst),
                at_default.down,
                at_once.down
            ),
        )
        .hint("Start slow and raise the rate until a node is marked DOWN; then check the last node's time against the dashed line.")
        .text(
            r#"
**The safe order for your own lab.** Never start with the house network.

1. **A virtual machine.** QEMU's user-mode network has its own DHCP and TFTP server, so nothing leaves the process and nothing needs root. QEMU 11.1.4's `qemu-options.hx`: `tftp=dir` will "activate a built-in TFTP server", `bootfile=file` will "broadcast file as the BOOTP filename", and its example (**not run**; no QEMU here) is `qemu-system-x86_64 -hda linux.img -boot n -device e1000,netdev=n1 -netdev user,id=n1,tftp=/path/to/tftp/files,bootfile=/pxelinux.0`. QEMU's own network-card ROMs (`pc-bios/pxe-e1000.rom`, `efi-e1000.rom`) come with iPXE's source in its tree, so the VM's firmware already is iPXE.
2. **The isolated cable.** `laptoptwo` as server with the full-mode configuration above on `enp2s0f1` only, `laptopone` as client. Check `nmcli connection show` first: if the cable is a shared connection ("Shared to other computers", whose default is 10.42.0.1/24), NetworkManager already runs a DHCP server on it, and dnsmasq would be the second. Both ports report `Supports Wake-on: pumbg` and `Wake-on: g` (`sudo ethtool`, 9 December 2026 (UTC)); `g` is wake on a magic packet, so the server can wake the client if the firmware's Wake-on-LAN setting is on. The configuration hands out a plain `ipxe.efi`, which suits `laptopone` (Secure Boot off), not `laptoptwo`. Booting `laptopone` from the network means changing its boot order, which nothing in this lesson did.
3. **Proxy mode** on the house network, only once the first two work, and never full mode there.
"#,
        )
        .text(
            "**What you can do now**

- Read a DHCP exchange packet by packet: `op`, `xid`, `yiaddr`, `siaddr`, the boot file and options 53, 54, 60, 66, 67 and 93, with 7 for x86-64 UEFI.
- Say which OFFER a phone, a BIOS PXE client and an EDK II client take, and why a second full DHCP server breaks a house while a proxy does not.
- Configure dnsmasq for full or proxy DHCP, files by architecture, and iPXE without the endless chain-load.
- Count TFTP's packets and round trips, and say when TFTP takes minutes where HTTP takes seconds.
- Say where the initramfs finds root, and what a diskless node does with `root=UUID=…`.
- Pace a thousand power-saving resumes with `ResumeRate` and `ResumeTimeout` against one image server, and batch reboots yourself.

Next: what the node boots into.",
        )
}

/// A hex dump of `bytes`, sixteen to a line, with offsets.
fn hex_dump(bytes: &[u8]) -> String {
    let mut out = String::new();
    for (row, chunk) in bytes.chunks(16).enumerate() {
        if row > 0 {
            out.push('\n');
        }
        let _ = write!(out, "{:04x} ", row * 16);
        for b in chunk {
            let _ = write!(out, " {b:02x}");
        }
    }
    out
}

// One DHCP exchange on a home network.

/// Who sends or receives a packet: the lanes of the chart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Who {
    Client,
    Phone,
    Router,
    Laptop,
}

impl Who {
    fn lane(self) -> usize {
        self as usize
    }

    fn name(self) -> &'static str {
        match self {
            Self::Client => "the client",
            Self::Phone => "the phone",
            Self::Router => "the router",
            Self::Laptop => "laptopthree",
        }
    }
}

const LANE_X: [f64; 4] = [50.0, 150.0, 250.0, 350.0];
const LANE_NAMES: [&str; 4] = ["PXE client", "phone", "router", "laptopthree"];
const ROUTER: [u8; 4] = [192, 168, 1, 1];
const LAPTOP: [u8; 4] = [192, 168, 1, 10];
const NONE: [u8; 4] = [0, 0, 0, 0];

/// What dnsmasq is configured as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    /// Full DHCP, `dhcp-boot=undionly.kpxe` for everyone.
    OneFile,
    /// Full DHCP, the file chosen by option 93.
    ByArch,
    /// Proxy DHCP with a `pxe-service` for each architecture.
    Proxy,
}

const MODES: [&str; 3] = ["full, one file", "full, by arch", "proxy"];

/// One DHCP packet as the chart shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Packet {
    from: Who,
    /// `None` is a broadcast.
    to: Option<Who>,
    /// Option 53.
    kind: u8,
    /// To UDP port 4011, not 67 or 68.
    port4011: bool,
    yiaddr: [u8; 4],
    siaddr: [u8; 4],
    file: String,
    /// Options other than 53, as (number, value).
    options: Vec<(u8, String)>,
}

impl Packet {
    fn op(&self) -> u8 {
        if matches!(self.kind, 1 | 3) { 1 } else { 2 }
    }

    fn kind_name(&self) -> &'static str {
        match self.kind {
            1 => "DISCOVER",
            2 => "OFFER",
            3 => "REQUEST",
            _ => "ACK",
        }
    }

    fn option(&self, n: u8) -> Option<&str> {
        self.options
            .iter()
            .find(|(k, _)| *k == n)
            .map(|(_, v)| v.as_str())
    }

    /// The short label drawn over its arrow.
    fn label(&self) -> String {
        let port = if self.port4011 { " :4011" } else { "" };
        match self.kind {
            2 | 5 if self.yiaddr != NONE && self.file.is_empty() => {
                format!("{} .{}", self.kind_name(), self.yiaddr[3])
            }
            2 | 5 if self.file.is_empty() => format!("{} no addr", self.kind_name()),
            2 | 5 if self.yiaddr != NONE => {
                format!("{} .{} +file", self.kind_name(), self.yiaddr[3])
            }
            2 | 5 => format!("{} {}", self.kind_name(), self.file),
            _ => format!("{}{port}", self.kind_name()),
        }
    }
}

fn dotted(a: [u8; 4]) -> String {
    format!("{}.{}.{}.{}", a[0], a[1], a[2], a[3])
}

/// The boot file a full-mode dnsmasq names for a client with option 93
/// `arch` (`None`: the client sent none).
fn full_file(mode: Mode, arch: Option<u16>) -> &'static str {
    match (mode, arch) {
        (Mode::ByArch, Some(7)) => "ipxe.efi",
        _ => "undionly.kpxe",
    }
}

/// The file a client of this firmware can run.
fn runnable(uefi: bool) -> &'static str {
    if uefi { "ipxe.efi" } else { "undionly.kpxe" }
}

/// How the exchange ends.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Outcome {
    client_addr: [u8; 4],
    client_server: Who,
    /// The boot file the client ends with, and from where.
    file: String,
    file_from: [u8; 4],
    phone_addr: [u8; 4],
    phone_server: Who,
    /// Seconds the client waited before choosing.
    waited: u32,
}

/// One DHCP exchange: its packets in order, and how it ends.
fn exchange(mode: Mode, uefi: bool, late: bool) -> (Vec<Packet>, Outcome) {
    let arch_v = arch(uefi);
    let mut out = vec![
        Packet {
            from: Who::Client,
            to: None,
            kind: 1,
            port4011: false,
            yiaddr: NONE,
            siaddr: NONE,
            file: String::new(),
            options: vec![(60, class_id(uefi)), (93, arch_v.to_string())],
        },
        Packet {
            from: Who::Phone,
            to: None,
            kind: 1,
            port4011: false,
            yiaddr: NONE,
            siaddr: NONE,
            file: String::new(),
            options: Vec::new(),
        },
    ];
    let router_offer = |to: Who, last: u8| Packet {
        from: Who::Router,
        to: Some(to),
        kind: 2,
        port4011: false,
        yiaddr: [192, 168, 1, last],
        siaddr: NONE,
        file: String::new(),
        options: vec![
            (54, dotted(ROUTER)),
            (3, dotted(ROUTER)),
            (6, dotted(ROUTER)),
        ],
    };
    let router = [
        router_offer(Who::Client, 101),
        router_offer(Who::Phone, 102),
    ];
    let mut laptop = Vec::new();
    if mode == Mode::Proxy {
        // Only the PXE client says PXEClient; a UEFI one is sent to 4011.
        let mut options = vec![(54, dotted(LAPTOP)), (60, "PXEClient".to_owned())];
        if !uefi {
            options.push((43, "PXE menu".to_owned()));
        }
        laptop.push(Packet {
            from: Who::Laptop,
            to: Some(Who::Client),
            kind: 2,
            port4011: false,
            yiaddr: NONE,
            siaddr: if uefi { LAPTOP } else { NONE },
            file: String::new(),
            options,
        });
    } else {
        for (to, last, a) in [(Who::Client, 201, Some(arch_v)), (Who::Phone, 202, None)] {
            laptop.push(Packet {
                from: Who::Laptop,
                to: Some(to),
                kind: 2,
                port4011: false,
                yiaddr: [192, 168, 1, last],
                siaddr: LAPTOP,
                file: full_file(mode, a).to_owned(),
                // Router, but no DNS server: the figure's dnsmasq has
                // `port=0`, and rfc2131.c adds option 6 only while its
                // DNS listens on port 53.
                options: vec![(54, dotted(LAPTOP)), (3, dotted(LAPTOP))],
            });
        }
    }
    let offers: Vec<Packet> = if late {
        laptop.iter().chain(router.iter()).cloned().collect()
    } else {
        router.iter().chain(laptop.iter()).cloned().collect()
    };
    out.extend(offers.iter().cloned());

    // The phone takes the first offer addressed to it.
    let phone_offer = offers
        .iter()
        .find(|p| p.to == Some(Who::Phone))
        .cloned()
        .expect("the router always answers the phone");
    // The PXE client prefers an offer that carries a boot file; in proxy
    // mode the address comes from the router and the file from dnsmasq.
    let client_offer = offers
        .iter()
        .filter(|p| p.to == Some(Who::Client) && p.yiaddr != NONE)
        .max_by_key(|p| (!p.file.is_empty(), p.from == Who::Laptop))
        .cloned()
        .expect("the router always answers the client");
    for (who, offer) in [(Who::Phone, &phone_offer), (Who::Client, &client_offer)] {
        out.push(Packet {
            from: who,
            to: None,
            kind: 3,
            port4011: false,
            yiaddr: NONE,
            siaddr: NONE,
            file: String::new(),
            options: vec![
                (50, dotted(offer.yiaddr)),
                (54, dotted(LANE_SERVER[offer.from.lane()])),
            ],
        });
        let mut ack = offer.clone();
        ack.kind = 5;
        out.push(ack);
    }
    let (file, file_from) = if mode == Mode::Proxy {
        let file = runnable(uefi).to_owned();
        // A BIOS ROM asks for the boot item it chose from the option 43
        // menu; a UEFI client simply asks again.
        let mut options = vec![(60, class_id(uefi)), (93, arch_v.to_string())];
        if !uefi {
            options.push((43, "item".to_owned()));
        }
        out.push(Packet {
            from: Who::Client,
            to: Some(Who::Laptop),
            kind: 3,
            port4011: true,
            yiaddr: NONE,
            siaddr: NONE,
            file: String::new(),
            options,
        });
        out.push(Packet {
            from: Who::Laptop,
            to: Some(Who::Client),
            kind: 5,
            port4011: true,
            // dnsmasq's proxy reply zeroes yiaddr; only its boot-server
            // reply to a boot item copies the client's own address back.
            yiaddr: if uefi { NONE } else { client_offer.yiaddr },
            siaddr: LAPTOP,
            file: file.clone(),
            options: vec![(54, dotted(LAPTOP)), (60, "PXEClient".to_owned())],
        });
        (file, LAPTOP)
    } else {
        (client_offer.file.clone(), client_offer.siaddr)
    };
    // A BIOS client waits 12 s when no offer says PXEClient.
    let any_pxe = offers
        .iter()
        .any(|p| p.to == Some(Who::Client) && p.option(60) == Some("PXEClient"));
    let waited = if uefi || any_pxe { 4 } else { 12 };
    let outcome = Outcome {
        client_addr: client_offer.yiaddr,
        client_server: client_offer.from,
        file,
        file_from,
        phone_addr: phone_offer.yiaddr,
        phone_server: phone_offer.from,
        waited,
    };
    (out, outcome)
}

/// Each lane's own address, for option 54.
const LANE_SERVER: [[u8; 4]; 4] = [NONE, NONE, ROUTER, LAPTOP];

/// The DHCP exchange of a home network, packet by packet.
#[derive(Clone, Debug)]
pub struct Dora {
    mode: Mode,
    uefi: bool,
    late: bool,
    shown: usize,
}

impl Dora {
    /// `mode` (`one`, `arch` or `proxy`; `one`), `uefi` (1 or 0; 1),
    /// `late` (1: the router answers after dnsmasq; 0).
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            mode: match spec.text("mode", "one") {
                "arch" => Mode::ByArch,
                "proxy" => Mode::Proxy,
                _ => Mode::OneFile,
            },
            uefi: spec.whole("uefi", 1) != 0,
            late: spec.whole("late", 0) != 0,
            shown: 0,
        }
    }

    fn run(&self) -> (Vec<Packet>, Outcome) {
        exchange(self.mode, self.uefi, self.late)
    }

    fn done(&self) -> bool {
        self.shown >= self.run().0.len()
    }

    /// Whether the client ends with a file its firmware can run.
    fn boots(&self) -> bool {
        self.done() && self.run().1.file == runnable(self.uefi)
    }

    /// Whether dnsmasq would leave the phone alone whatever the timing.
    fn safe(&self) -> bool {
        [false, true]
            .iter()
            .all(|late| exchange(self.mode, self.uefi, *late).1.phone_server == Who::Router)
    }

    fn mode_index(&self) -> usize {
        match self.mode {
            Mode::OneFile => 0,
            Mode::ByArch => 1,
            Mode::Proxy => 2,
        }
    }

    /// Lines of the box under the chart, for packet `p` (numbered `n`).
    fn detail(p: &Packet, n: usize) -> [String; 3] {
        let to = p.to.map_or("everyone".to_owned(), |w| w.name().to_owned());
        let port = if p.port4011 {
            "4011"
        } else if p.op() == 1 {
            "67"
        } else {
            "68"
        };
        let first = format!(
            "#{n} {} from {} to {to}, port {port}",
            p.kind_name(),
            p.from.name()
        );
        let file = if p.file.is_empty() { "none" } else { &p.file };
        let second = format!(
            "op {} yiaddr {} siaddr {} file {file}",
            p.op(),
            dotted(p.yiaddr),
            dotted(p.siaddr)
        );
        let mut third = format!("53={}", p.kind);
        for (k, v) in &p.options {
            let _ = write!(third, "  {k}={v}");
        }
        [first, second, third]
    }

    /// The phone's gateway: whoever gave it its address.
    fn phone_gateway(o: &Outcome) -> [u8; 4] {
        if o.phone_server == Who::Laptop {
            LAPTOP
        } else {
            ROUTER
        }
    }

    fn runs(&self, o: &Outcome) -> &'static str {
        if o.file == runnable(self.uefi) {
            "runs it"
        } else {
            "cannot run it"
        }
    }

    fn firmware(&self) -> &'static str {
        if self.uefi { "UEFI" } else { "BIOS" }
    }

    fn result_lines(&self) -> [String; 3] {
        let (_, o) = self.run();
        [
            format!(
                "Client: {} from {} after {} s",
                dotted(o.client_addr),
                o.client_server.name(),
                o.waited
            ),
            format!(
                "File {} from {}: {} {}",
                o.file,
                dotted(o.file_from),
                self.firmware(),
                self.runs(&o)
            ),
            format!(
                "Phone: {} from {}, gateway {}",
                dotted(o.phone_addr),
                o.phone_server.name(),
                dotted(Self::phone_gateway(&o))
            ),
        ]
    }
}

impl Figure for Dora {
    fn size(&self) -> (u32, u32) {
        (400, 340)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let (packets, outcome) = self.run();
        let mut svg = Svg::new();
        let done = self.done();
        for (i, name) in LANE_NAMES.iter().enumerate() {
            svg.text((LANE_X[i], 14.0), "lf-mid lf-small lf-bold", name);
            let address = match i {
                0 if done => dotted(outcome.client_addr),
                1 if done => dotted(outcome.phone_addr),
                0 | 1 => "no address".to_owned(),
                2 => dotted(ROUTER),
                _ => dotted(LAPTOP),
            };
            svg.text((LANE_X[i], 27.0), "lf-mid lf-tiny lf-muted", &address);
            svg.line((LANE_X[i], 33.0), (LANE_X[i], 224.0), "lf-rule");
        }
        for (i, p) in packets.iter().take(self.shown).enumerate() {
            let y = 48.0 + 17.0 * i as f64;
            let class = if i + 1 == self.shown {
                "lf-accent-line"
            } else {
                "lf-line"
            };
            let from = LANE_X[p.from.lane()];
            let gap_x = match p.to {
                None => {
                    if p.from.lane() > 0 {
                        svg.arrow((from, y), (LANE_X[0] + 3.0, y), class);
                    }
                    svg.arrow((from, y), (LANE_X[3] - 3.0, y), class);
                    from + 50.0
                }
                Some(to) => {
                    let end = LANE_X[to.lane()];
                    let dir = if end > from { 1.0 } else { -1.0 };
                    svg.arrow((from, y), (end - 3.0 * dir, y), class);
                    from + 50.0 * dir
                }
            };
            svg.text((gap_x, y - 4.0), "lf-mid lf-tiny", &p.label());
        }
        svg.rect((6.0, 232.0, 388.0, 56.0), 4.0, "lf-box");
        if self.shown == 0 {
            svg.text(
                (14.0, 250.0),
                "lf-small",
                "Nothing sent yet: press Next packet.",
            );
        } else {
            let lines = Self::detail(&packets[self.shown - 1], self.shown);
            svg.text((14.0, 248.0), "lf-small", &lines[0]);
            svg.text((14.0, 264.0), "lf-tiny lf-mono", &lines[1]);
            svg.text((14.0, 279.0), "lf-tiny lf-mono", &lines[2]);
        }
        if done {
            let [client, file, phone] = self.result_lines();
            let good = outcome.file == runnable(self.uefi);
            svg.text((8.0, 302.0), "lf-small", &client);
            svg.text(
                (8.0, 317.0),
                if good {
                    "lf-small lf-good"
                } else {
                    "lf-small lf-bad"
                },
                &file,
            );
            svg.text(
                (8.0, 332.0),
                if outcome.phone_server == Who::Laptop {
                    "lf-small lf-bad"
                } else {
                    "lf-small"
                },
                &phone,
            );
        } else {
            svg.text(
                (8.0, 306.0),
                "lf-small lf-muted",
                &format!("{} of {} packets", self.shown, packets.len()),
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("mode", "dnsmasq", &MODES, self.mode_index()),
            pick(
                "firmware",
                "Client",
                &["BIOS", "UEFI"],
                usize::from(self.uefi),
            ),
            toggle("late", "Router answers after dnsmasq", self.late),
            button(
                "next",
                if self.done() {
                    "Start again"
                } else {
                    "Next packet"
                },
                true,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(o) = action.picked("mode") {
            self.mode = [Mode::OneFile, Mode::ByArch, Mode::Proxy][o.min(2)];
            self.shown = 0;
        }
        if let Some(o) = action.picked("firmware") {
            self.uefi = o == 1;
            self.shown = 0;
        }
        match action.pressed() {
            Some("late") => {
                self.late = !self.late;
                self.shown = 0;
            }
            Some("next") => {
                if self.done() {
                    self.shown = 0;
                } else {
                    self.shown += 1;
                }
            }
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let (packets, _) = self.run();
        let setting = format!(
            "dnsmasq is {}, the client is {}, and the router answers {} dnsmasq",
            MODES[self.mode_index()],
            if self.uefi { "UEFI" } else { "BIOS" },
            if self.late { "after" } else { "before" }
        );
        if self.shown == 0 {
            return format!("Nothing sent yet; {setting}.");
        }
        let p = &packets[self.shown - 1];
        let now = format!(
            "Packet {} of {}: {} from {} to {}",
            self.shown,
            packets.len(),
            p.kind_name(),
            p.from.name(),
            p.to.map_or("everyone", Who::name)
        );
        if self.done() {
            let (_, o) = self.run();
            format!(
                "{now}, the last: the client has {} from {} after waiting {} s and boot file {} from {}, which its {} firmware {}, and the phone has {} from {} with gateway {} and {} ({setting}).",
                dotted(o.client_addr),
                o.client_server.name(),
                o.waited,
                o.file,
                dotted(o.file_from),
                self.firmware(),
                self.runs(&o),
                dotted(o.phone_addr),
                o.phone_server.name(),
                dotted(Self::phone_gateway(&o)),
                if o.phone_server == Who::Laptop {
                    "no DNS server"
                } else {
                    "the router as DNS server"
                }
            )
        } else {
            format!("{now}; {setting}.")
        }
    }

    fn reached(&self, goal: &str) -> bool {
        let (_, o) = self.run();
        all_wanted(goal, |key, want| match key {
            "phone" => {
                self.done()
                    && match want {
                        "laptop" => o.phone_server == Who::Laptop,
                        "router" => o.phone_server == Who::Router,
                        _ => false,
                    }
            }
            "boots" => flag(want, self.boots()),
            "safe" => flag(want, self.safe()),
            "wrongarch" => flag(want, self.done() && !self.boots()),
            "mode" => want == ["one", "arch", "proxy"][self.mode_index()],
            "uefi" => flag(want, self.uefi),
            _ => false,
        })
    }
}

// TFTP block by block, beside HTTP.

const FILES: [&str; 2] = ["iPXE, 1 MiB", "kernel and initramfs, 100 MB"];
const BLOCKS: [u64; 5] = [512, 1024, 1428, 1468, 4096];
/// Round trip in seconds and loss, for each pick.
const NETS: [(f64, f64); 4] = [(0.0002, 0.0), (0.001, 0.0), (0.001, 0.01), (0.01, 0.0)];
const NET_NAMES: [&str; 4] = ["0.2 ms", "1 ms", "1 ms, 1 % loss", "10 ms"];

/// One boot file by TFTP and by HTTP.
#[derive(Clone, Debug)]
pub struct Tftp {
    file: usize,
    block: usize,
    window: bool,
    net: usize,
}

impl Tftp {
    /// `file` (`ipxe` or `kernel`; `ipxe`), `blksize` (one of 512, 1024,
    /// 1428, 1468, 4096; 512), `window` (1 or 4; 1), `net` (0 to 3; 1).
    #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
    pub fn new(spec: &FigureSpec) -> Self {
        let blk = spec.whole("blksize", 512);
        Self {
            file: usize::from(spec.text("file", "ipxe") == "kernel"),
            block: BLOCKS
                .iter()
                .position(|b| i64::try_from(*b).ok() == Some(blk))
                .unwrap_or(0),
            window: spec.whole("window", 1) == 4,
            net: spec.whole("net", 1).clamp(0, 3) as usize,
        }
    }

    fn size(&self) -> u64 {
        if self.file == 0 { IPXE } else { KERNEL }
    }

    fn blk(&self) -> u64 {
        BLOCKS[self.block]
    }

    fn win(&self) -> u64 {
        if self.window { 4 } else { 1 }
    }

    fn tftp(&self) -> f64 {
        let (rtt, loss) = NETS[self.net];
        tftp_time(self.size(), self.blk(), rtt, loss, self.win())
    }

    fn http(&self) -> f64 {
        let (rtt, loss) = NETS[self.net];
        http_time(self.size(), rtt, loss)
    }

    fn packets(&self) -> u64 {
        tftp_packets(self.size(), self.blk())
    }
}

impl Figure for Tftp {
    fn size(&self) -> (u32, u32) {
        (400, 318)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let frags = fragments(self.blk());
        svg.text(
            (8.0, 14.0),
            "lf-small lf-bold",
            &format!(
                "{} DATA packets of {} bytes, {}",
                num(self.packets()),
                num(self.blk()),
                if frags == 1 {
                    "each in one frame".to_owned()
                } else {
                    format!("each cut into {frags} IP fragments")
                }
            ),
        );
        // The ladder: client on the left, server on the right.
        let (cx, sx) = (70.0, 330.0);
        svg.text((cx, 34.0), "lf-mid lf-small", "client (firmware)");
        svg.text((sx, 34.0), "lf-mid lf-small", "server (dnsmasq)");
        svg.line((cx, 40.0), (cx, 150.0), "lf-rule");
        svg.line((sx, 40.0), (sx, 150.0), "lf-rule");
        let mut y = 48.0;
        let negotiated = self.blk() != 512 || self.window;
        let mut rows: Vec<(bool, String)> = vec![(true, "RRQ ipxe.efi to port 69".to_owned())];
        if negotiated {
            rows.push((false, "OACK".to_owned()));
            rows.push((true, "ACK 0".to_owned()));
        }
        let w = self.win();
        let mut block = 1;
        while rows.len() < 7 {
            let last = block + w - 1;
            if w == 1 {
                rows.push((false, format!("DATA {block}")));
            } else {
                rows.push((false, format!("DATA {block} to {last}")));
            }
            rows.push((true, format!("ACK {last}")));
            block = last + 1;
        }
        for (up, label) in rows.iter().take(7) {
            let (a, b) = if *up { (cx, sx) } else { (sx, cx) };
            svg.arrow((a, y), (b, y + 10.0), "lf-line");
            svg.text((200.0, y + 1.0), "lf-mid lf-tiny", label);
            y += 15.0;
        }
        let (_, loss) = NETS[self.net];
        let lines = [
            format!(
                "Each round: {} + {:.1} µs on the wire{}",
                NET_NAMES[self.net].split(',').next().unwrap_or(""),
                on_wire(self.blk()) * w as f64 * 1e6,
                if loss > 0.0 { " + 3 s per loss" } else { "" }
            ),
            if self.packets() > 65_535 {
                "More than 65 535 blocks: the 16-bit block number wraps".to_owned()
            } else {
                format!("Block numbers 1 to {}", num(self.packets()))
            },
        ];
        svg.text((8.0, 170.0), "lf-small", &lines[0]);
        svg.text(
            (8.0, 186.0),
            if self.packets() > 65_535 {
                "lf-small lf-warn"
            } else {
                "lf-small"
            },
            &lines[1],
        );
        // Two bars on a log scale of seconds, 1 ms to 10 000 s, ending
        // short of the times written at the right.
        let (left, span) = (50.0, 266.0);
        let at = |t: f64| left + span * (t.clamp(1e-3, 1e4).log10() + 3.0) / 7.0;
        let bars = [
            ("TFTP", self.tftp(), "lf-fill-warn"),
            ("HTTP", self.http(), "lf-fill-good"),
        ];
        for (i, (name, t, class)) in bars.iter().enumerate() {
            let y = 206.0 + 28.0 * i as f64;
            svg.text((8.0, y + 11.0), "lf-small lf-bold", name);
            svg.rect((left, y, (at(*t) - left).max(2.0), 14.0), 2.0, class);
            svg.text(
                (392.0, y + 11.0),
                "lf-small lf-end",
                &format!("{}{}", if loss > 0.0 { "about " } else { "" }, secs(*t)),
            );
        }
        let base = 264.0;
        svg.line((left, base), (left + span, base), "lf-line");
        for (k, label) in [
            "1 ms", "10 ms", "0.1 s", "1 s", "10 s", "100 s", "1000 s", "10⁴ s",
        ]
        .iter()
        .enumerate()
        {
            let x = left + span * k as f64 / 7.0;
            svg.line((x, base), (x, base + 4.0), "lf-line");
            if k % 2 == 1 {
                svg.text((x, base + 16.0), "lf-mid lf-tiny", label);
            }
        }
        let one = at(1.0);
        svg.line((one, 200.0), (one, base), "lf-bad-line lf-dash");
        svg.text(
            (8.0, 306.0),
            "lf-small",
            &format!(
                "TFTP takes {:.0} times as long as HTTP",
                (self.tftp() / self.http()).max(1.0)
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("file", "File", &FILES, self.file),
            pick(
                "blksize",
                "Block size",
                &["512", "1024", "1428", "1468", "4096"],
                self.block,
            ),
            toggle("window", "Window of 4 blocks (RFC 7440)", self.window),
            pick("net", "Round trip", &NET_NAMES, self.net),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(o) = action.picked("file") {
            self.file = o.min(1);
        }
        if let Some(o) = action.picked("blksize") {
            self.block = o.min(BLOCKS.len() - 1);
        }
        if let Some(o) = action.picked("net") {
            self.net = o.min(NETS.len() - 1);
        }
        if action.pressed() == Some("window") {
            self.window = !self.window;
        }
    }

    fn readout(&self) -> String {
        let (_, loss) = NETS[self.net];
        let about = if loss > 0.0 { "an expected " } else { "" };
        format!(
            "{} in {} DATA packets of {} bytes ({}), {} at a time, over a {} round trip: TFTP takes {about}{}, HTTP over TCP {}.",
            FILES[self.file],
            num(self.packets()),
            num(self.blk()),
            if fragments(self.blk()) == 1 {
                "one frame each".to_owned()
            } else {
                format!("{} fragments each", fragments(self.blk()))
            },
            self.win(),
            NET_NAMES[self.net],
            secs(self.tftp()),
            secs(self.http())
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let (rtt, loss) = NETS[self.net];
        all_wanted(goal, |key, want| match key {
            "file" => want == ["ipxe", "kernel"][self.file],
            "rtt" => want
                .parse::<f64>()
                .is_ok_and(|w| (w - rtt * 1000.0).abs() < 1e-9),
            "loss" => flag(want, loss > 0.0),
            "window" => want.parse::<u64>().ok() == Some(self.win()),
            "frag" => flag(want, fragments(self.blk()) > 1),
            "under" => flag(want, self.tftp() < 1.0),
            "blksize" => want.parse::<u64>().ok() == Some(self.blk()),
            _ => false,
        })
    }
}

// From firmware to root, as a state machine.

const ANSWERS: [&str; 4] = [
    "ipxe.efi to all",
    "iPXE, then script",
    "script URL to all",
    "undionly.kpxe",
];
const ROOTS: [&str; 3] = ["root=UUID (disk)", "NFS root", "in memory"];

/// Where a boot ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    Loop,
    NoFile,
    WrongArch,
    NoRoot,
    Running,
}

impl End {
    fn key(self) -> &'static str {
        match self {
            Self::Loop => "loop",
            Self::NoFile => "nofile",
            Self::WrongArch => "wrongarch",
            Self::NoRoot => "noroot",
            Self::Running => "running",
        }
    }

    fn says(self) -> &'static str {
        match self {
            Self::Loop => "iPXE loads iPXE for ever: the endless chain-load",
            Self::NoFile => "the firmware's TFTP cannot fetch a URL: no boot",
            Self::WrongArch => "a BIOS program on UEFI firmware: no boot",
            Self::NoRoot => "the network boot worked; the boot did not",
            Self::Running => "the system runs, and slurmd can register",
        }
    }
}

/// The stages of one boot, as (stage, what it did), and where it ends.
fn chain(answer: usize, root: usize) -> (Vec<(&'static str, String)>, End) {
    let mut rows = vec![
        (
            "Firmware",
            "UEFI x86-64 starts its network stack".to_owned(),
        ),
        (
            "PXE DHCP",
            format!(
                "option 93 = 7; answer: {}",
                match answer {
                    0 | 1 => "ipxe.efi",
                    2 => "http://…/boot.ipxe",
                    _ => "undionly.kpxe",
                }
            ),
        ),
    ];
    match answer {
        2 => {
            rows.push(("TFTP", "RRQ for 'http://…': error 1, not found".to_owned()));
            return (rows, End::NoFile);
        }
        3 => {
            rows.push(("TFTP", "undionly.kpxe arrives".to_owned()));
            rows.push(("Start NBP", "not a UEFI image: refused".to_owned()));
            return (rows, End::WrongArch);
        }
        _ => rows.push(("TFTP", "ipxe.efi arrives".to_owned())),
    }
    for copy in 1..=3 {
        rows.push(("iPXE", format!("copy {copy} of iPXE starts")));
        if answer == 0 {
            if copy == 3 {
                return (rows, End::Loop);
            }
            rows.push(("iPXE DHCP", "sends option 175; answer: ipxe.efi".to_owned()));
            rows.push(("chain", "ipxe.efi again".to_owned()));
        } else {
            break;
        }
    }
    rows.push((
        "iPXE DHCP",
        "sends option 175; answer: the script".to_owned(),
    ));
    rows.push(("HTTP", "boot.ipxe: kernel, initrd, boot".to_owned()));
    rows.push(("HTTP", "vmlinuz and initrd.img arrive".to_owned()));
    rows.push(("Kernel", "starts, unpacks the initramfs".to_owned()));
    let (says, end) = match root {
        0 => ("no disk has that UUID: a shell", End::NoRoot),
        1 => ("mounts 10.42.0.1:/srv/root by NFS", End::Running),
        _ => ("the image is already in memory", End::Running),
    };
    rows.push(("initramfs", says.to_owned()));
    (rows, end)
}

/// One node's boot from firmware to root.
#[derive(Clone, Debug)]
pub struct Chain {
    answer: usize,
    root: usize,
    shown: usize,
}

impl Chain {
    /// `answer` (0 to 3; 0), `root` (0 to 2; 0).
    #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            answer: spec.whole("answer", 0).clamp(0, 3) as usize,
            root: spec.whole("root", 0).clamp(0, 2) as usize,
            shown: 0,
        }
    }

    fn path(&self) -> (Vec<(&'static str, String)>, End) {
        chain(self.answer, self.root)
    }

    fn done(&self) -> bool {
        self.shown >= self.path().0.len()
    }

    /// Where the boot has ended, once it has.
    fn end(&self) -> Option<End> {
        self.done().then(|| self.path().1)
    }
}

impl Figure for Chain {
    fn size(&self) -> (u32, u32) {
        (400, 336)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let (rows, _) = self.path();
        let mut svg = Svg::new();
        svg.text(
            (8.0, 14.0),
            "lf-small lf-bold",
            &format!("DHCP: {}; root: {}", ANSWERS[self.answer], ROOTS[self.root]),
        );
        for (i, (stage, did)) in rows.iter().take(self.shown).enumerate() {
            let y = 24.0 + 26.0 * i as f64;
            let last = i + 1 == self.shown;
            svg.rect(
                (8.0, y, 96.0, 20.0),
                4.0,
                if last { "lf-c2 lf-chosen" } else { "lf-c2" },
            );
            svg.text((56.0, y + 14.0), "lf-mid lf-small", stage);
            svg.text((112.0, y + 14.0), "lf-small", did);
        }
        if let Some(end) = self.end() {
            let class = if end == End::Running {
                "lf-small lf-bold lf-good"
            } else {
                "lf-small lf-bold lf-bad"
            };
            svg.text((8.0, 328.0), class, &format!("End: {}", end.says()));
        } else {
            svg.text(
                (8.0, 328.0),
                "lf-small lf-muted",
                &format!("Stage {} of {}", self.shown, rows.len()),
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("answer", "DHCP answers", &ANSWERS, self.answer),
            pick("root", "Kernel's root", &ROOTS, self.root),
            button(
                "step",
                if self.done() {
                    "Start again"
                } else {
                    "Next step"
                },
                true,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(o) = action.picked("answer") {
            self.answer = o.min(ANSWERS.len() - 1);
            self.shown = 0;
        }
        if let Some(o) = action.picked("root") {
            self.root = o.min(ROOTS.len() - 1);
            self.shown = 0;
        }
        if action.pressed() == Some("step") {
            if self.done() {
                self.shown = 0;
            } else {
                self.shown += 1;
            }
        }
    }

    fn readout(&self) -> String {
        let (rows, _) = self.path();
        let setting = format!(
            "the DHCP server answers {} and the kernel's root is {}",
            ANSWERS[self.answer], ROOTS[self.root]
        );
        if self.shown == 0 {
            return format!("Powered off; {setting}.");
        }
        let (stage, did) = &rows[self.shown - 1];
        match self.end() {
            Some(end) => format!(
                "Stage {} of {}, {stage}: {did}. The boot ends: {}. ({setting}.)",
                self.shown,
                rows.len(),
                end.says()
            ),
            None => format!(
                "Stage {} of {}, {stage}: {did}; {setting}.",
                self.shown,
                rows.len()
            ),
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "state" => self.end().is_some_and(|e| e.key() == want),
            "answer" => want.parse::<usize>().ok() == Some(self.answer),
            _ => false,
        })
    }
}

// A thousand nodes resumed against one image server.

const NODES: usize = 1000;
/// Seconds from a node's resume request to its image download: firmware
/// (60 s, the model's), EDK II's 4 s of DHCP, and iPXE by TFTP.
fn before_image() -> f64 {
    60.0 + 4.0 + tftp_time(IPXE, DNSMASQ_BLKSIZE, 0.001, 0.0, 1)
}
/// Seconds from the image's arrival to slurmd's registration (the model's).
const AFTER_IMAGE: f64 = 30.0;
/// A node's own link, bits a second (the model's).
const NODE_LINK: f64 = 10e9;
const LINKS: [u32; 3] = [10, 25, 100];
const IMAGES: [u64; 3] = [100_000_000, 500_000_000, 2_000_000_000];
const TIMEOUTS: [u32; 3] = [60, 300, 600];

/// How a resume of every node turns out.
#[derive(Clone, Debug, PartialEq)]
struct BootRun {
    /// Nodes marked DOWN for missing `ResumeTimeout`.
    down: usize,
    /// Seconds from the first request to the last node's registration.
    last: f64,
    /// The longest any node took from its own request.
    worst: f64,
    /// Each node's request time and registration time, in order.
    nodes: Vec<(f64, f64)>,
}

/// Resume [`NODES`] nodes at `rate` a minute against a server of
/// `link_gbps`, each fetching `image` bytes, under `timeout` seconds.
/// Downloads share the server's data rate equally (each at most its own
/// link's), so they finish in the order they start: the model tracks the
/// bytes each active download has had, and the head's finishing point.
#[allow(clippy::cast_precision_loss)]
fn boot_run(rate: u32, link_gbps: u32, image: u64, timeout: u32) -> BootRun {
    let share = 1448.0 / 1538.0 / 8.0;
    let server = f64::from(link_gbps) * 1e9 * share;
    let node_cap = NODE_LINK * share;
    let image = image as f64;
    let gap = 60.0 / f64::from(rate.max(1));
    let requests: Vec<f64> = (0..NODES).map(|i| i as f64 * gap).collect();
    let pre = before_image();
    let mut active: VecDeque<(usize, f64)> = VecDeque::new();
    let mut served = 0.0;
    let mut t = 0.0;
    let mut next = 0;
    let mut up = vec![0.0; NODES];
    while next < NODES || !active.is_empty() {
        let n = active.len() as f64;
        let each = if active.is_empty() {
            0.0
        } else {
            node_cap.min(server / n)
        };
        let arrive = requests.get(next).map_or(f64::INFINITY, |r| r + pre);
        let finish = active
            .front()
            .map_or(f64::INFINITY, |(_, mark)| t + (mark - served) / each);
        if finish <= arrive {
            let (node, mark) = active.pop_front().expect("a download is active");
            served = mark;
            t = finish;
            up[node] = t + AFTER_IMAGE;
        } else {
            served += each * (arrive - t);
            t = arrive;
            active.push_back((next, served + image));
            next += 1;
        }
    }
    let nodes: Vec<(f64, f64)> = requests.into_iter().zip(up).collect();
    let took = nodes.iter().map(|(r, u)| u - r);
    let worst = took.clone().fold(0.0, f64::max);
    let down = took.filter(|d| *d > f64::from(timeout)).count();
    let last = nodes.iter().map(|(_, u)| *u).fold(0.0, f64::max);
    BootRun {
        down,
        last,
        worst,
        nodes,
    }
}

/// Whether a run brings every node up within ten minutes, none DOWN.
fn run_ok(run: &BootRun) -> bool {
    run.down == 0 && run.last <= 600.0
}

/// The slowest and fastest rates, in the slider's steps of 25, at which
/// every node is up within ten minutes and none is DOWN.
fn rates_that_work(link: u32, image: u64, timeout: u32) -> (u32, u32) {
    let ok: Vec<u32> = (1..=40)
        .map(|k| k * 25)
        .filter(|r| run_ok(&boot_run(*r, link, image, timeout)))
        .collect();
    (
        ok.first().copied().unwrap_or(0),
        ok.last().copied().unwrap_or(0),
    )
}

/// A thousand nodes resumed by Slurm.
#[derive(Clone, Debug)]
pub struct Scale {
    rate: u32,
    link: usize,
    image: usize,
    timeout: usize,
}

impl Scale {
    /// `rate` (25 to 1 000 a minute; 1 000), `link` (10, 25 or 100 Gb/s;
    /// 10), `image` (100, 500 or 2 000 MB; 500), `timeout` (60, 300 or 600
    /// s; 300).
    #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
    pub fn new(spec: &FigureSpec) -> Self {
        let find = |name: &str, list: &[u64], default: usize| {
            let want = spec.whole(name, -1);
            list.iter()
                .position(|v| i64::try_from(*v).ok() == Some(want))
                .unwrap_or(default)
        };
        Self {
            rate: (spec.whole("rate", 1000).clamp(25, 1000) as u32) / 25 * 25,
            link: find("link", &[10, 25, 100], 0),
            image: find("image", &[100, 500, 2000], 1),
            timeout: find("timeout", &[60, 300, 600], 1),
        }
    }

    fn run(&self) -> BootRun {
        boot_run(
            self.rate,
            LINKS[self.link],
            IMAGES[self.image],
            TIMEOUTS[self.timeout],
        )
    }
}

impl Figure for Scale {
    fn size(&self) -> (u32, u32) {
        (400, 320)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let run = self.run();
        let mut svg = Svg::new();
        let timeout = f64::from(TIMEOUTS[self.timeout]);
        let lines = [
            format!(
                "Last request at {}; last node up at {}",
                secs(run.nodes[NODES - 1].0),
                secs(run.last)
            ),
            format!(
                "Slowest node: {} from its request; {} marked DOWN",
                secs(run.worst),
                num(run.down as u64)
            ),
        ];
        svg.text((8.0, 14.0), "lf-small lf-bold", &lines[0]);
        svg.text(
            (8.0, 30.0),
            if run.down > 0 {
                "lf-small lf-bad"
            } else {
                "lf-small lf-good"
            },
            &lines[1],
        );
        // The chart: 0 to 1 200 s across, 0 to 1 000 nodes up.
        let (x0, x1, y0, y1) = (44.0, 388.0, 280.0, 50.0);
        let x = |t: f64| x0 + (x1 - x0) * (t / 1200.0).clamp(0.0, 1.0);
        let y = |n: f64| y0 - (y0 - y1) * n / 1000.0;
        svg.line((x0, y0), (x1, y0), "lf-line");
        svg.line((x0, y0), (x0, y1), "lf-line");
        for k in 0..=4 {
            let t = f64::from(k) * 300.0;
            svg.line((x(t), y0), (x(t), y0 + 4.0), "lf-line");
            // The last label ends at its tick, inside the figure.
            let (lx, class) = if k == 4 {
                (x(t) + 2.0, "lf-end lf-tiny")
            } else {
                (x(t), "lf-mid lf-tiny")
            };
            svg.text((lx, y0 + 16.0), class, &format!("{} min", k * 5));
        }
        for n in [0.0, 500.0, 1000.0] {
            svg.text((x0 - 4.0, y(n) + 4.0), "lf-end lf-tiny", &format!("{n:.0}"));
        }
        svg.line((x(600.0), y0), (x(600.0), y1), "lf-bad-line lf-dash");
        svg.text((x(600.0) + 4.0, y1 + 8.0), "lf-tiny", "10 min");
        let mut asked = format!("M{x0} {y0}");
        let mut came = format!("M{x0} {y0}");
        let mut ups: Vec<f64> = run.nodes.iter().map(|(_, u)| *u).collect();
        ups.sort_by(f64::total_cmp);
        for (i, (r, _)) in run.nodes.iter().enumerate() {
            if i % 10 == 9 || i + 1 == NODES {
                let _ = write!(asked, " L{:.1} {:.1}", x(*r), y((i + 1) as f64));
            }
        }
        for (i, u) in ups.iter().enumerate() {
            if i % 10 == 9 || i + 1 == NODES {
                let _ = write!(came, " L{:.1} {:.1}", x(*u), y((i + 1) as f64));
            }
        }
        svg.path(&asked, "lf-none lf-line lf-dash");
        svg.path(&came, "lf-none lf-accent-line");
        svg.text(
            (x0 + 6.0, 62.0),
            "lf-tiny lf-muted",
            "dashed: requests sent",
        );
        svg.text((x0 + 6.0, 74.0), "lf-tiny lf-accent", "solid: nodes up");
        svg.text(
            (8.0, 312.0),
            "lf-small",
            &format!(
                "ResumeTimeout {timeout:.0} s; {} MB images from {} Gb/s",
                IMAGES[self.image] / 1_000_000,
                LINKS[self.link]
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "rate",
                "ResumeRate",
                (25.0, 1000.0, 25.0),
                f64::from(self.rate),
                format!("{} nodes a minute", num(u64::from(self.rate))),
            ),
            pick(
                "link",
                "Image server",
                &["10 Gb/s", "25 Gb/s", "100 Gb/s"],
                self.link,
            ),
            pick("image", "Image", &["100 MB", "500 MB", "2 GB"], self.image),
            pick(
                "timeout",
                "ResumeTimeout",
                &["60 s", "300 s", "600 s"],
                self.timeout,
            ),
        ]
    }

    #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("rate")
            && v.is_finite()
        {
            self.rate = ((v.round().clamp(25.0, 1000.0) as u32) / 25) * 25;
        }
        if let Some(o) = action.picked("link") {
            self.link = o.min(LINKS.len() - 1);
        }
        if let Some(o) = action.picked("image") {
            self.image = o.min(IMAGES.len() - 1);
        }
        if let Some(o) = action.picked("timeout") {
            self.timeout = o.min(TIMEOUTS.len() - 1);
        }
    }

    fn readout(&self) -> String {
        let run = self.run();
        format!(
            "At {} resume requests a minute, the last of 1 000 goes out at {}; nodes take up to {} from their request, so {} of them miss ResumeTimeout={} s and are marked DOWN, and the last registers at {}.",
            num(u64::from(self.rate)),
            secs(run.nodes[NODES - 1].0),
            secs(run.worst),
            num(run.down as u64),
            TIMEOUTS[self.timeout],
            secs(run.last)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let run = self.run();
        all_wanted(goal, |key, want| match key {
            "ok" => flag(want, run_ok(&run)),
            "down" => want.parse::<usize>().ok() == Some(run.down),
            "link" => want.parse::<u32>().ok() == Some(LINKS[self.link]),
            "image" => want.parse::<u64>().ok() == Some(IMAGES[self.image] / 1_000_000),
            "timeout" => want.parse::<u32>().ok() == Some(TIMEOUTS[self.timeout]),
            "rate" => want.parse::<u32>().ok() == Some(self.rate),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use learn_types::{Answer as Asked, Step};

    use super::*;

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("operations.netboot.{key}");
        lesson
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {key}"))
    }

    fn asked(lesson: &Lesson, key: &str) -> (f64, f64) {
        match &question(lesson, key).answer {
            Asked::Number {
                value, tolerance, ..
            } => (*value, *tolerance),
            other => panic!("{key} is not a number: {other:?}"),
        }
    }

    fn goal(lesson: &Lesson, key: &str) -> (Box<dyn Figure>, String) {
        let q = question(lesson, key);
        let Asked::Goal { goal } = &q.answer else {
            panic!("{key} is not a goal");
        };
        let spec = q.figure.as_ref().expect("a goal has a figure");
        (figure(spec).expect("the figure exists"), goal.clone())
    }

    fn play(f: &mut dyn Figure, id: &str) {
        for _ in 0..40 {
            if f.controls().iter().any(|c| {
                matches!(c, Control::Button { id: b, label, .. } if *b == id && label == "Start again")
            }) {
                return;
            }
            f.act(&press(id));
        }
        panic!("{id} never ended");
    }

    #[test]
    fn the_lesson_has_its_shape() {
        let lesson = netboot();
        let steps = &lesson.steps;
        assert!((22..=25).contains(&steps.len()), "{} steps", steps.len());
        assert_eq!(lesson.questions().count(), 10);
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Asked::Goal { .. }))
            .count();
        assert_eq!(goals, 5);
        let numbers = lesson
            .questions()
            .filter(|q| matches!(q.answer, Asked::Number { .. }))
            .count();
        assert!(numbers >= 3);
        let mut texts = 0;
        for (i, step) in steps.iter().enumerate() {
            if matches!(step, Step::Text { .. }) {
                texts += 1;
                assert!(texts <= 2, "three text steps in a row at {i}");
            } else {
                texts = 0;
            }
            if matches!(step, Step::Figure { .. }) {
                assert!(
                    matches!(steps.get(i + 1), Some(Step::Question(_))),
                    "the figure at {i} is not followed by a question"
                );
            }
            if let Step::Text { body } = step {
                assert!(!body.contains('\u{2014}'), "an em dash at {i}");
            }
        }
        let figures: Vec<_> = steps
            .iter()
            .filter_map(|s| match s {
                Step::Figure { figure, .. } => Some(figure.id.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(figures, ["pxe-dora", "pxe-tftp", "pxe-chain", "pxe-scale"]);
        let Some(Step::Text { body }) = steps.last() else {
            panic!("it ends with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.ends_with("Next: what the node boots into."));
    }

    #[test]
    fn option_93_and_60_follow_edk2_and_iana() {
        assert_eq!(arch(true), 7);
        assert_eq!(arch(false), 0);
        assert_eq!(class_id(true), "PXEClient:Arch:00007:UNDI:003000");
        assert_eq!(
            class_id(true).len(),
            "PXEClient:Arch:xxxxx:UNDI:003000".len()
        );
        let lesson = netboot();
        let Asked::Choice { options, correct } = &question(&lesson, "arch").answer else {
            panic!("arch is a choice");
        };
        assert_eq!(options[*correct], "7");
    }

    #[test]
    fn the_read_request_is_rfc_1350_bytes() {
        let r = rrq("ipxe.efi", &[("blksize", "1468"), ("windowsize", "4")]);
        let mut want = vec![0u8, 1];
        want.extend(b"ipxe.efi\0octet\0blksize\x001468\0windowsize\x004\0");
        assert_eq!(r, want);
        let dump = hex_dump(&r);
        assert!(dump.starts_with("0000  00 01 69 70 78 65 2e 65 66 69 00 6f 63 74 65 74"));
        let lesson = netboot();
        let shown = lesson.steps.iter().any(|s| match s {
            Step::Text { body } => body.contains(&dump),
            _ => false,
        });
        assert!(shown, "the lesson shows the model's bytes");
    }

    #[test]
    fn tftp_counts_the_empty_last_block() {
        assert_eq!(tftp_packets(IPXE, 512), 2049);
        assert_eq!(tftp_packets(IPXE, 1024), 1025);
        assert_eq!(tftp_packets(IPXE, 1468), 715);
        assert_eq!(tftp_packets(KERNEL, 1468), 68_120);
        assert!(tftp_packets(KERNEL, 1468) > 65_535);
        assert_eq!(fragments(1468), 1);
        assert_eq!(fragments(1469), 2);
        assert_eq!(fragments(4096), 3);
        assert_eq!(DNSMASQ_BLKSIZE, 1468);
        let lesson = netboot();
        assert_eq!(asked(&lesson, "blocks").0, 2049.0);
    }

    #[test]
    fn tftp_times_follow_the_model() {
        let ms = 0.001;
        let t512 = tftp_time(IPXE, 512, ms, 0.0, 1);
        assert!((t512 - 2.0585).abs() < 0.001, "{t512}");
        assert!(tftp_time(IPXE, 1024, ms, 0.0, 1) > 1.0);
        assert!(tftp_time(IPXE, 1428, ms, 0.0, 1) < 1.0);
        let t1468 = tftp_time(IPXE, 1468, ms, 0.0, 1);
        assert!((t1468 - 0.7238).abs() < 0.001, "{t1468}");
        // The scale figure's caption: 0.19 s with a window of 4.
        let w4 = tftp_time(IPXE, 1468, ms, 0.0, 4);
        assert!((w4 - 0.19).abs() < 0.005, "{w4}");
        let k = tftp_time(KERNEL, 1468, ms, 0.0, 1);
        assert!((k - 68.958).abs() < 0.01, "{k}");
        let lossy = tftp_time(KERNEL, 1468, ms, 0.01, 1);
        assert!(lossy > 4000.0 && lossy < 4400.0, "{lossy}");
        let h = http_time(KERNEL, ms, 0.0);
        assert!(h > 0.8 && h < 0.9, "{h}");
        let hl = http_time(KERNEL, ms, 0.01);
        assert!(hl > 5.0 && hl < 6.5, "{hl}");
        assert!(http_time(IPXE, ms, 0.0) < 0.02);
        let lesson = netboot();
        let (value, tol) = asked(&lesson, "kernelsecs");
        assert!((value - k).abs() <= tol);
    }

    #[test]
    fn the_tftp_goal_has_one_answer() {
        let lesson = netboot();
        let (mut f, g) = goal(&lesson, "tftpfast");
        assert!(!f.reached(&g));
        let mut found = Vec::new();
        for (b, size) in BLOCKS.iter().enumerate() {
            f.act(&choose("blksize", b));
            if f.reached(&g) {
                found.push(*size);
            }
        }
        // 1 428 also fits one frame: both are answers the explanation
        // allows for; 1 468 is the one it names.
        assert_eq!(found, [1428, 1468]);
        f.act(&choose("blksize", 3));
        assert!(f.reached(&g));
        f.act(&press("window"));
        assert!(!f.reached(&g), "the goal is lock step");
    }

    #[test]
    fn the_tftp_figure_draws_and_warns_of_the_wrap() {
        let mut f = Tftp::new(&fig("pxe-tftp"));
        assert!(f.draw().contains("DATA 1"));
        assert!(f.readout().contains("2\u{202f}049 DATA packets"));
        f.act(&choose("file", 1));
        f.act(&choose("blksize", 3));
        assert!(f.draw().contains("wraps"));
        assert!(f.readout().contains("HTTP over TCP"));
        f.act(&press("window"));
        assert!(f.draw().contains("DATA 1 to 4"));
    }

    #[test]
    fn the_phone_goal_needs_full_mode_and_a_late_router() {
        let lesson = netboot();
        let (_, g) = goal(&lesson, "phone");
        for mode in 0..3 {
            for fw in 0..2 {
                for late in [false, true] {
                    let mut f = Dora::new(&fig("pxe-dora"));
                    f.act(&choose("mode", mode));
                    f.act(&choose("firmware", fw));
                    if late {
                        f.act(&press("late"));
                    }
                    assert!(!f.reached(&g), "not before the end");
                    play(&mut f, "next");
                    assert_eq!(f.reached(&g), mode < 2 && late, "{mode} {fw} {late}");
                }
            }
        }
    }

    #[test]
    fn the_proxy_goal_needs_proxy_mode() {
        let lesson = netboot();
        let (_, g) = goal(&lesson, "proxyboot");
        let mut ways = Vec::new();
        for mode in 0..3 {
            for fw in 0..2 {
                for late in [false, true] {
                    let mut f = Dora::new(&fig("pxe-dora"));
                    f.act(&choose("mode", mode));
                    f.act(&choose("firmware", fw));
                    if late {
                        f.act(&press("late"));
                    }
                    play(&mut f, "next");
                    if f.reached(&g) {
                        ways.push((mode, fw, late));
                    }
                }
            }
        }
        assert_eq!(
            ways,
            [(2, 0, false), (2, 0, true), (2, 1, false), (2, 1, true)]
        );
    }

    #[test]
    fn a_proxy_offer_leaves_yiaddr_zero() {
        let (packets, o) = exchange(Mode::Proxy, true, false);
        let proxy = packets
            .iter()
            .find(|p| p.from == Who::Laptop && p.kind == 2)
            .expect("a proxy offer");
        assert_eq!(proxy.yiaddr, NONE);
        assert_eq!(proxy.siaddr, LAPTOP);
        assert_eq!(proxy.option(60), Some("PXEClient"));
        assert_eq!(proxy.to, Some(Who::Client));
        assert!(proxy.file.is_empty());
        assert!(
            packets
                .iter()
                .all(|p| p.from != Who::Laptop || p.to != Some(Who::Phone))
        );
        assert!(
            packets
                .iter()
                .any(|p| p.port4011 && p.kind == 5 && p.file == "ipxe.efi")
        );
        assert_eq!(o.client_addr, [192, 168, 1, 101]);
        assert_eq!(o.file, "ipxe.efi");
        // The UEFI client's ACK on port 4011 leaves yiaddr zero too.
        let ack = packets
            .iter()
            .find(|p| p.port4011 && p.kind == 5)
            .expect("an ACK on 4011");
        assert_eq!(ack.yiaddr, NONE);
        // No proxy packet carries a lease, netmask, router or DNS server.
        for p in packets.iter().filter(|p| p.from == Who::Laptop) {
            for n in [51, 1, 3, 6] {
                assert!(p.option(n).is_none(), "option {n}");
            }
        }
        // BIOS: no siaddr in the offer, and the PXE menu; the boot-server
        // reply to the chosen item echoes the client's address.
        let (packets, o) = exchange(Mode::Proxy, false, true);
        let proxy = packets
            .iter()
            .find(|p| p.from == Who::Laptop && p.kind == 2)
            .expect("a proxy offer");
        assert_eq!(proxy.siaddr, NONE);
        assert!(proxy.option(43).is_some());
        let ask = packets
            .iter()
            .find(|p| p.port4011 && p.kind == 3)
            .expect("a boot-server request");
        assert_eq!(ask.option(43), Some("item"));
        let ack = packets
            .iter()
            .find(|p| p.port4011 && p.kind == 5)
            .expect("a boot-server ACK");
        assert_eq!(ack.yiaddr, [192, 168, 1, 101]);
        assert_eq!(o.file, "undionly.kpxe");
        assert_eq!(o.waited, 4);
    }

    #[test]
    fn port_0_means_no_dns_server_from_laptopthree() {
        for mode in [Mode::OneFile, Mode::ByArch] {
            let (packets, o) = exchange(mode, true, true);
            for p in packets.iter().filter(|p| p.from == Who::Laptop) {
                assert!(p.option(6).is_none());
                assert_eq!(p.option(3), Some("192.168.1.10"));
            }
            assert_eq!(o.phone_server, Who::Laptop);
        }
        let mut f = Dora::new(&fig("pxe-dora").set("mode", "arch").set("late", 1));
        play(&mut f, "next");
        assert!(
            f.readout()
                .contains("gateway 192.168.1.10 and no DNS server")
        );
    }

    #[test]
    fn option_175_is_written_bare() {
        let lesson = netboot();
        let Asked::Word { accepted } = &question(&lesson, "fixline").answer else {
            panic!("fixline is a word");
        };
        assert!(accepted.iter().all(|a| !a.contains("option:")));
        assert!(accepted.iter().any(|a| a == "dhcp-userclass=set:ipxe,iPXE"));
    }

    #[test]
    fn full_mode_and_the_wrong_file() {
        let (_, o) = exchange(Mode::OneFile, true, false);
        assert_eq!(o.file, "undionly.kpxe");
        assert_eq!(o.client_server, Who::Laptop);
        assert_eq!(o.phone_server, Who::Router);
        let (_, o) = exchange(Mode::ByArch, true, true);
        assert_eq!(o.file, "ipxe.efi");
        assert_eq!(o.phone_server, Who::Laptop);
        // A BIOS client hears no PXEClient in full mode and waits 12 s.
        let (_, o) = exchange(Mode::ByArch, false, false);
        assert_eq!((o.file.as_str(), o.waited), ("undionly.kpxe", 12));
        let mut f = Dora::new(&fig("pxe-dora"));
        play(&mut f, "next");
        assert!(f.reached("wrongarch=1"));
        assert!(f.draw().contains("cannot run it"));
    }

    #[test]
    fn the_dora_chart_fits() {
        for mode in 0..3 {
            for fw in 0..2 {
                for late in [false, true] {
                    let (packets, _) = exchange(
                        [Mode::OneFile, Mode::ByArch, Mode::Proxy][mode],
                        fw == 1,
                        late,
                    );
                    assert!(packets.len() <= 11, "{} rows", packets.len());
                    for (i, p) in packets.iter().enumerate() {
                        assert!(p.label().chars().count() <= 18, "{}", p.label());
                        let [a, b, c] = Dora::detail(p, i + 1);
                        assert!(a.chars().count() <= 58, "{a}");
                        assert!(b.chars().count() <= 64, "{b}");
                        assert!(c.chars().count() <= 64, "{c}");
                    }
                    let mut f = Dora::new(&fig("pxe-dora"));
                    f.act(&choose("mode", mode));
                    f.act(&choose("firmware", fw));
                    if late {
                        f.act(&press("late"));
                    }
                    play(&mut f, "next");
                    for line in f.result_lines() {
                        assert!(line.chars().count() <= 60, "{line}");
                    }
                    assert!(f.readout().ends_with(").") && f.readout().matches(". ").count() == 0);
                }
            }
        }
    }

    #[test]
    fn the_chain_ends_as_the_text_says() {
        assert_eq!(chain(0, 0).1, End::Loop);
        assert_eq!(chain(1, 0).1, End::NoRoot);
        assert_eq!(chain(1, 1).1, End::Running);
        assert_eq!(chain(1, 2).1, End::Running);
        assert_eq!(chain(2, 1).1, End::NoFile);
        assert_eq!(chain(3, 1).1, End::WrongArch);
        let loads = chain(0, 0).0.iter().filter(|(s, _)| *s == "iPXE").count();
        assert_eq!(loads, 3);
        for a in 0..4 {
            for r in 0..3 {
                let (rows, _) = chain(a, r);
                assert!(rows.len() <= 11, "{a} {r}");
                for (stage, did) in rows {
                    assert!(stage.len() <= 14 && did.chars().count() <= 44, "{did}");
                }
            }
        }
    }

    #[test]
    fn the_noroot_goal_is_reached_by_stepping() {
        let lesson = netboot();
        let (mut f, g) = goal(&lesson, "noroot");
        assert!(!f.reached(&g));
        play(f.as_mut(), "step");
        assert!(f.reached("state=loop"));
        f.act(&choose("answer", 1));
        assert!(!f.reached(&g), "not before it is played");
        play(f.as_mut(), "step");
        assert!(f.reached(&g));
        assert!(f.readout().contains("the boot did not"));
        let mut found = Vec::new();
        for a in 0..4 {
            for r in 0..3 {
                f.act(&choose("answer", a));
                f.act(&choose("root", r));
                play(f.as_mut(), "step");
                if f.reached(&g) {
                    found.push((a, r));
                }
            }
        }
        assert_eq!(found, [(1, 0)]);
    }

    #[test]
    fn the_scale_model_and_its_numbers() {
        let pre = before_image();
        assert!((pre - 64.724).abs() < 0.001, "{pre}");
        let once = boot_run(1000, 10, 500_000_000, 300);
        assert_eq!(once.down, 990);
        let default = boot_run(300, 10, 500_000_000, 300);
        assert_eq!(default.down, 778);
        let best = boot_run(150, 10, 500_000_000, 300);
        assert!(run_ok(&best));
        assert!((best.last - 519.6).abs() < 0.5, "{}", best.last);
        let slow = boot_run(100, 10, 500_000_000, 300);
        assert_eq!(slow.down, 0);
        assert!((slow.nodes[NODES - 1].0 - 599.4).abs() < 0.01);
        assert!(slow.last > 600.0);
        assert_eq!(rates_that_work(10, 500_000_000, 300), (125, 200));
        // Slurm's default ResumeTimeout cannot be met in this model.
        assert_eq!(rates_that_work(10, 500_000_000, 60), (0, 0));
        assert!(boot_run(25, 100, 100_000_000, 60).down > 0);
        // Equal shares: the image server never sends faster than its link.
        let total = 1000.0 * 500e6 / (10e9 * 1448.0 / 1538.0 / 8.0);
        assert!(once.last >= total);
        let lesson = netboot();
        let (value, tol) = asked(&lesson, "minutes");
        assert!((value - 400.0 / 60.0).abs() <= tol);
    }

    #[test]
    fn the_stagger_goal_is_a_window_of_rates() {
        let lesson = netboot();
        let (mut f, g) = goal(&lesson, "stagger");
        assert!(!f.reached(&g));
        let mut ok = Vec::new();
        for k in 1..=40 {
            f.act(&Action::Set("rate".to_owned(), f64::from(k * 25)));
            if f.reached(&g) {
                ok.push(k * 25);
            }
        }
        assert_eq!(ok, [125, 150, 175, 200]);
        f.act(&choose("link", 1));
        assert!(!f.reached(&g), "the goal names the 10 Gb/s server");
        assert!(f.draw().contains("10 min"));
        assert!(f.readout().contains("ResumeTimeout=300 s"));
    }

    #[test]
    fn every_figure_draws_within_its_box() {
        for id in ["pxe-dora", "pxe-tftp", "pxe-chain", "pxe-scale"] {
            let f = figure(&fig(id)).expect("a figure");
            let (w, h) = f.size();
            assert!(w <= 400 && h <= 340, "{id}");
            assert!(!f.readout().is_empty());
            assert!(f.controls().len() <= 4);
        }
        let lesson = netboot();
        assert!(!lesson.summary.contains('`'));
    }
}
