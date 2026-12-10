"""Sort kernel log lines into GPU Xids and block-device errors.

    python3 -I xids.py FILE
    sudo dmesg | python3 -I xids.py -

An Xid is a line containing "NVRM: Xid (", as NVIDIA's "Xid Errors" pages
say to grep for, with the bus id bare (0000:03:00) or as PCI:0000:03:00.
Each is looked up in a small table copied from NVIDIA's Xid catalogue
(Docs Hub, last updated 4 December 2026): its mnemonic, its Tenant
In-Operation Action (what to do now) and its Tenant Investigatory Action.
An Xid not in the table is printed as such: look it up.

A block-device error is a line of the form the kernel prints from
blk_print_req_error() (block/blk-mq.c, Linux 7.0):
"<status> error, dev <disk>, sector <n> op ...".

At the end, the lab's site rule (the site's, not NVIDIA's): drain a node
whose Xids ask for RESET_GPU, CONTACT_SUPPORT or RESTART_BM now, or whose
Xid 154 asks for more than none; and list each disk with its errors.
"""
import re
import sys

CATALOGUE = {
    13: ("ROBUST_CHANNEL_GR_EXCEPTION", "RESTART_APP", "WORKFLOW_XID_13"),
    31: ("ROBUST_CHANNEL_FIFO_ERROR_MMU_ERR_FLT", "RESTART_APP", "WORKFLOW_XID_31"),
    43: ("ROBUST_CHANNEL_RESETCHANNEL_VERIF_ERROR", "IGNORE", "REPORT_ISSUE"),
    48: ("ROBUST_CHANNEL_GPU_ECC_DBE", "WORKFLOW_XID_DBE", "WORKFLOW_XID_DBE"),
    63: ("INFOROM_DRAM_RETIREMENT_EVENT", "RESET_GPU_DEFERRED", "RESET_GPU_DEFERRED"),
    64: ("INFOROM_DRAM_RETIREMENT_FAILURE", "RESET_GPU", "CONTACT_SUPPORT"),
    79: ("ROBUST_CHANNEL_GPU_HAS_FALLEN_OFF_THE_BUS", "CONTACT_SUPPORT", "CONTACT_SUPPORT"),
    92: ("EXCESSIVE_SBE_INTERRUPTS", "IGNORE", "CONTACT_SUPPORT"),
    94: ("ROBUST_CHANNEL_CONTAINED_ERROR", "RESTART_APP", "IGNORE"),
    95: ("ROBUST_CHANNEL_UNCONTAINED_ERROR", "RESET_GPU", "IGNORE"),
    119: ("GSP_RPC_TIMEOUT", "RESET_GPU", "REPORT_ISSUE"),
    154: ("GPU_RECOVERY_ACTION_CHANGED", "XID_154", "XID_154"),
}
DRAIN = {"RESET_GPU", "CONTACT_SUPPORT", "RESTART_BM"}
XID = re.compile(r"NVRM: Xid \((?:PCI:)?([0-9a-fA-F]{4}:[0-9a-fA-F]{2}:[0-9a-fA-F]{2})\): (\d+), ?(.*)")
BLOCK = re.compile(r"\] (.+?) error, dev (\S+), sector (\d+) op 0x[0-9a-f]+:\((\w+)\)")


def main():
    if len(sys.argv) != 2:
        sys.exit("usage: python3 -I xids.py FILE (or - for standard input)")
    f = sys.stdin if sys.argv[1] == "-" else open(sys.argv[1], errors="replace")
    drain, disks, others = [], {}, 0
    for number, line in enumerate(f, 1):
        m = XID.search(line)
        if m:
            bus, code, data = m.group(1), int(m.group(2)), m.group(3)
            name, now, then = CATALOGUE.get(code, ("not in the lab's table", "?", "?"))
            print(f"line {number}: Xid {code} on {bus}: {name}; now {now}, then {then}")
            if now in DRAIN:
                drain.append(f"line {number} (Xid {code}, {now})")
            if code == 154 and not re.search(r"to 0x0 \(none\)", data):
                drain.append(f"line {number} (Xid 154: {data.split(' to ')[-1]})")
            continue
        m = BLOCK.search(line)
        if m:
            status, dev, sector, op = m.groups()
            print(f"line {number}: {status} error on {dev}, sector {sector}, {op}")
            disks.setdefault(dev, []).append(int(sector))
            continue
        others += 1
    print(f"{others} other line{'' if others == 1 else 's'}")
    for dev, sectors in sorted(disks.items()):
        print(f"disk {dev}: {len(sectors)} error{'' if len(sectors) == 1 else 's'}, sectors {', '.join(map(str, sorted(set(sectors))))}")
    if drain:
        print("drain the node: " + "; ".join(drain))
    else:
        print("no Xid asks for the node to be drained")


if __name__ == "__main__":
    main()
