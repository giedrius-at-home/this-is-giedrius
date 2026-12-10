"""Build two frames of a TCP connection to an iperf3 server, field by field.

Frame 1 is the SYN a Linux laptop sends to port 5201; frame 2 is the
client's first data segment, iperf3's 37-byte cookie. Both are Ethernet II,
IPv4 and TCP, with both checksums computed. They are printed as `xxd`
prints bytes and, with --pcap FILE, written as a pcap file (magic a1b2c3d4,
version 2.4, link type 1, no FCS: what a capture on Linux holds).

    python3 -I frame.py                    print both frames
    python3 -I frame.py --pcap lab.pcap    and write them to lab.pcap
    python3 -I frame.py --pcap bad.pcap --flip ttl    one bit of frame 1's TTL
    python3 -I frame.py --pcap bad.pcap --flip data   one bit of frame 2's data

--flip changes one bit AFTER the checksums are computed, as damage on the
way would. Addresses are documentation ones: RFC 9542 MACs, RFC 5737 IPs.
"""

import struct
import sys

SRC_MAC, DST_MAC = bytes.fromhex("00005e005301"), bytes.fromhex("00005e005302")
SRC_IP, DST_IP = bytes([192, 0, 2, 10]), bytes([192, 0, 2, 20])
SPORT, DPORT = 51000, 5201
ISN, PEER_ISN = 0x6B8B4567, 0x327B23C6  # the server's ISN, as if from its SYN-ACK
TSVAL, PEER_TSVAL = 0x0012D687, 0x0009FBF1
COOKIE = b"learnnetworkslabcookieabcdefghijklmn\0"  # 36 letters and a zero: 37


def checksum(data: bytes) -> int:
    """RFC 1071: the ones'-complement sum of 16-bit words, inverted."""
    if len(data) % 2:
        data += b"\0"
    s = sum(int.from_bytes(data[i:i + 2], "big") for i in range(0, len(data), 2))
    while s >> 16:
        s = (s & 0xFFFF) + (s >> 16)
    return ~s & 0xFFFF


def tcp(seq, ack, flags, window, options, data):
    """A TCP header with its checksum over the pseudo-header, then the data."""
    hdr = struct.pack("!HHIIBBHHH", SPORT, DPORT, seq, ack,
                      (20 + len(options)) // 4 << 4, flags, window, 0, 0) + options
    pseudo = SRC_IP + DST_IP + struct.pack("!BBH", 0, 6, len(hdr) + len(data))
    return hdr[:16] + struct.pack("!H", checksum(pseudo + hdr + data)) + hdr[18:] + data


def ipv4(ident, segment, ttl=64):
    """An IPv4 header of 20 bytes, DF set, with its header checksum."""
    hdr = struct.pack("!BBHHHBBH4s4s", 0x45, 0, 20 + len(segment), ident,
                      0x4000, ttl, 6, 0, SRC_IP, DST_IP)
    return hdr[:10] + struct.pack("!H", checksum(hdr)) + hdr[12:] + segment


def ethernet(packet):
    return DST_MAC + SRC_MAC + b"\x08\x00" + packet


def frames():
    # Linux's SYN options, in Linux's order: MSS 1460, SACK permitted,
    # timestamps (echo 0), a no-op, window scale 10.
    syn_opts = (b"\x02\x04\x05\xb4" + b"\x04\x02"
                + b"\x08\x0a" + struct.pack("!II", TSVAL, 0)
                + b"\x01" + b"\x03\x03\x0a")
    syn = ethernet(ipv4(0x1C46, tcp(ISN, 0, 0x02, 64240, syn_opts, b"")))
    # After the handshake: two no-ops and timestamps on every segment.
    ts = b"\x01\x01\x08\x0a" + struct.pack("!II", TSVAL + 1, PEER_TSVAL)
    data = ethernet(ipv4(0x1C47, tcp(ISN + 1, PEER_ISN + 1, 0x18, 502, ts, COOKIE)))
    return [bytearray(syn), bytearray(data)]


def xxd(b):
    """Lines as `xxd` prints them: offset, 16 bytes in pairs, then ASCII."""
    for off in range(0, len(b), 16):
        row = b[off:off + 16]
        pairs = " ".join(row[i:i + 2].hex() for i in range(0, len(row), 2))
        text = "".join(chr(c) if 32 <= c < 127 else "." for c in row)
        print(f"{off:08x}: {pairs:<39}  {text}")


def write_pcap(path, frames):
    """pcap in this machine's byte order, as libpcap writes it."""
    with open(path, "wb") as f:
        # magic, version 2.4, two reserved words, snaplen, link type 1
        f.write(struct.pack("=IHHIIII", 0xA1B2C3D4, 2, 4, 0, 0, 262144, 1))
        for i, fr in enumerate(frames):
            # 2026-12-10 09:00:00 UTC, then a millisecond later
            f.write(struct.pack("=IIII", 1796893200, i * 1000, len(fr), len(fr)))
            f.write(fr)


def main(argv):
    fs = frames()
    flip = argv[argv.index("--flip") + 1] if "--flip" in argv else None
    if flip == "ttl":
        fs[0][14 + 8] ^= 0x01        # IPv4 byte 8 of frame 1
    elif flip == "data":
        fs[1][-37] ^= 0x01           # the first byte of the cookie
    elif flip is not None:
        sys.exit("--flip takes ttl or data")
    for n, (name, fr) in enumerate(zip(("SYN", "data"), fs), 1):
        ihl = (fr[14] & 0x0F) * 4
        print(f"frame {n}: {name}, {len(fr)} bytes; IPv4 checksum 0x{fr[24:26].hex()},"
              f" TCP checksum 0x{fr[14 + ihl + 16:14 + ihl + 18].hex()}")
        xxd(fr)
    if "--pcap" in argv:
        path = argv[argv.index("--pcap") + 1]
        write_pcap(path, fs)
        print(f"wrote {path}: 24 + {len(fs)} x 16 bytes of headers"
              f" + {sum(map(len, fs))} bytes of frames")


main(sys.argv[1:])
