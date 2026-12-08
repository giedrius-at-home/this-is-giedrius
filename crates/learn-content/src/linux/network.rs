//! Lesson 9: networking from the command line: addresses, routes, sockets.
//!
//! Its figures: an address cut into network and host bits, a routing
//! table searched for the longest match, a server whose bind address
//! decides who can connect, and the time a transfer takes.

use learn_types::{FigureSpec, Lesson, fig};

use crate::bits::register::superscript;
use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![lesson()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "net-cidr" => Box::new(Cidr::new(spec)),
        "net-route" => Box::new(Routing::new(spec)),
        "net-bind" => Box::new(Bind::new(spec)),
        "net-transfer" => Box::new(Transfer::new(spec)),
        _ => return None,
    })
}

fn lesson() -> Lesson {
    Lesson::new("linux", "network", "Addresses, routes and sockets", 16)
        .summary("Work out from the command line why one machine cannot reach a service on another: read an address and its prefix as bits, predict the route a packet takes, say from a bind address who can connect, and turn a link speed into the time a transfer takes.")
        .text(
            "A training job cannot reach the object store. A dashboard answers on the server and not from your laptop. `curl` hangs. Each of these is settled from the command line by walking up the same five layers, and this lesson gives you each layer, the command that shows it and the arithmetic behind it. (How TCP behaves under load, RDMA and InfiniBand belong to the course *Networks and interconnects*.)

1. A **link**: an **interface**, a network card, real or virtual, joined to a cable, a radio or a virtual switch. It has a **MAC address** of 48 bits, which matters only to the machines on the same link.
2. An **IP address** with a **prefix**: the address the rest of the world uses for the interface, and which other addresses are its neighbours.
3. A **route**: where a packet for a given destination goes next.
4. A **port**, on TCP or UDP: which program on the machine the data is for.
5. A **name**, turned into an address by DNS before anything is sent.

The first two layers are one command each:

```
$ ip -br link
lo      UNKNOWN  00:00:00:00:00:00  <LOOPBACK,UP,LOWER_UP>
eth0    UP       00:00:5e:00:53:17  <BROADCAST,MULTICAST,UP,LOWER_UP>
$ ip -br addr
lo      UNKNOWN  127.0.0.1/8 ::1/128
eth0    UP       10.0.3.17/24 fe80::200:5eff:fe00:5317/64
```

`-br` is for brief. `lo` is the **loopback** interface, which leads back to the machine itself; its state always reads UNKNOWN. Your card may be called `ens3` or `enp3s0` in place of `eth0`.

> On your Mac there is no `ip` and no `ss`. `ifconfig`, `netstat -rn`, `route -n get 1.2.3.4` and `lsof -nP -iTCP -sTCP:LISTEN` answer the same questions.",
        )
        .text(
            "An IPv4 address is a **32-bit number**. It is written as four decimal numbers, one per byte (an **octet**), with dots between: `10.0.3.17` is the bytes 10, 0, 3 and 17, the number `0x0A000311`.

The `/24` after it is the **prefix length**: the first 24 bits name the **network**, and the other 32 − 24 = 8 bits name the **host** within it. Writing an address this way is called **CIDR** notation. Everything else follows by masking, as in the first lessons of *How bits move*:

- the **netmask** is 24 ones and then 8 zeros: `255.255.255.0`;
- address AND netmask is the **network address**, with every host bit 0: `10.0.3.0`;
- with every host bit 1 it is the **broadcast address**, which reaches every machine of the network: `10.0.3.255`;
- those two are not given to machines, so 8 host bits leave 2⁸ − 2 = **254 usable addresses**: `10.0.3.1` to `10.0.3.254`.

A prefix need not end at a dot. A `/22` leaves 10 host bits and a `/26` leaves 6, and the boundary then runs through the middle of an octet.",
        )
        .figure(
            fig("net-cidr"),
            "The 32 bits of 10.0.3.17. Slide the prefix length and watch the boundary move: each bit it hands to the hosts doubles the network.",
        )
        .number(
            "hosts22",
            "The address is `10.0.3.17/22`. How many usable host addresses does its network have?",
            1022.0,
            "addresses",
            "A /22 leaves 32 − 22 = 10 host bits, and 2¹⁰ − 2 = 1 022. The boundary falls inside the third octet: 3 is `0000 0011`, and the prefix keeps only its first six bits, `0000 00`. So the network address is `10.0.0.0`, not `10.0.3.0`, the broadcast address is `10.0.3.255`, and the hosts run from `10.0.0.1` to `10.0.3.254`. The network address is whatever the mask leaves, and you only see it by writing the octet in bits.",
        )
        .hint("How many of the 32 bits are left for hosts? Two of their patterns are taken.")
        .goal(
            "sixtytwo",
            "A rack holds 62 machines. Give this network room for exactly 62 hosts.",
            fig("net-cidr"),
            "hosts=62",
            "62 + 2 = 64 = 2⁶, so six host bits and a prefix of 32 − 6 = /26. The last octet of the netmask is `1100 0000`, which is 192: `255.255.255.192`. Cut this way, the old /24 becomes four networks of 62 hosts, starting at `.0`, `.64`, `.128` and `.192`. `10.0.3.17` is in the first, `10.0.3.0/26`, whose broadcast address is `10.0.3.63`.",
        )
        .hint("With n host bits there are 2ⁿ − 2 usable addresses. Which n gives 62?")
        .text(
            "Two addresses are on the **same network** when their network bits are equal: `(a XOR b) AND netmask` is zero. A machine makes this test for every packet it sends, and the answer decides whether the packet goes straight to the other machine or to a router.

Take `10.0.3.17` and `10.0.12.200` with a `/20`. The first 16 bits are equal. A /20 keeps four more, the top half of the third octet: 3 is `0000 0011` and 12 is `0000 1100`, and both start `0000`. Same network: `10.0.0.0/20`, which runs up to `10.0.15.255`.

Some ranges you should know on sight:

- `10.0.0.0/8`, `172.16.0.0/12` and `192.168.0.0/16` are **private**: anyone may use them inside a network, and the internet does not route them. The middle one ends at `172.31.255.255`;
- `127.0.0.0/8` is **loopback**: the machine itself;
- `169.254.0.0/16` is **link-local**: what an interface gives itself when nobody hands it an address, and where cloud machines find their metadata service;
- `100.64.0.0/10` is **shared address space**, set aside for providers that put many customers behind one public address (carrier-grade NAT). Overlay networks such as Tailscale hand out addresses from it too, which is why your own server is reached at an address that starts with 100;
- `192.0.2.0/24`, `198.51.100.0/24` and `203.0.113.0/24` are kept for **documentation**, and stand for \"some public address\" in this lesson.

**IPv6** addresses have 128 bits, written as eight groups of four hex digits, with `::` in place of one run of zeros: `2001:db8::17`. The prefix arithmetic is the same, and a network is normally a `/64`. `::1` is loopback and `fe80::/10` is link-local, which is the second address of `eth0` in the output above.",
        )
        .goal(
            "shared",
            "`10.0.3.17` and `10.0.12.200`: find the **longest** prefix that still has both in one network.",
            fig("net-cidr").set("second", "10.0.12.200"),
            "longest=1&addr=10.0.3.17&second=10.0.12.200",
            "Compare the bits from the left. The first two octets are equal: 16 bits. In the third, 3 is `0000 0011` and 12 is `0000 1100`: four more bits agree and the fifth does not. So /20 is the longest prefix that holds both, and at /21 they part, into `10.0.0.0/21` and `10.0.8.0/21`. The number of equal leading bits is the count of leading zeros of a XOR b, a single instruction on any processor.

Try `172.20.5.9` with `172.31.255.254`: the answer is /12, the private range itself.",
        )
        .hint("Lengthen the prefix until the second address falls outside, then go back one.")
        .text(
            "The kernel keeps a **routing table**. Each line is a prefix, and what to do with a packet whose destination lies in it. Here is a cluster node with two cards, `eth0` on the main network and `eth1` on a storage network:

```
$ ip route
default via 10.0.3.1 dev eth0 proto dhcp src 10.0.3.17 metric 100
10.0.0.0/16 via 10.0.3.254 dev eth0
10.0.3.0/24 dev eth0 proto kernel scope link src 10.0.3.17
192.168.50.0/24 dev eth1 proto kernel scope link src 192.168.50.17
```

For each packet the kernel takes every line whose prefix contains the destination, and of those it uses the one with the **longest prefix**: the most specific route wins, wherever it stands in the list. `default` is `0.0.0.0/0`, a prefix of no bits. It contains every address, and wins only when nothing else matches.

The line that wins gives the **next hop**:

- a line with `scope link` and no `via` is a network the machine is attached to. The destination is a neighbour on that link, and the packet goes straight to it;
- a line with `via` hands the packet to a **gateway**, a router on one of the attached networks, which repeats the lookup in its own table.

Either way the last step is over a link, where frames are addressed by MAC. The kernel asks the link who has the next hop's address (this is **ARP**) and keeps the answers in its neighbour table:

```
$ ip neigh
10.0.3.1 dev eth0 lladdr 00:00:5e:00:53:01 REACHABLE
10.0.3.254 dev eth0 lladdr 00:00:5e:00:53:fe STALE
```

You never have to do the lookup by hand. `ip route get` asks the kernel which route and which source address it would use:

```
$ ip route get 10.0.7.9
10.0.7.9 via 10.0.3.254 dev eth0 src 10.0.3.17 uid 1000
    cache
```",
        )
        .figure(
            fig("net-route"),
            "The same table. Every line is tested against the destination and the longest match wins. Try the three destinations, then move the sliders and watch lines start and stop matching.",
        )
        .goal(
            "second",
            "Change the destination so that the packet leaves through the second gateway, `10.0.3.254`.",
            fig("net-route"),
            "via=10.0.3.254",
            "The line `10.0.0.0/16 via 10.0.3.254` has to be the longest match. So the destination must begin `10.0`, to be inside the /16, and its third number must not be 3, or the /24 of the attached network is longer and wins. `10.0.7.40` matches two lines, the default with 0 bits and the /16, and the /16 wins.

Now move the second number off 0. `10.1.7.40` is outside `10.0.0.0/16` and leaves by the default route, although it looks as internal as the others. Only the bits under the mask count.",
        )
        .hint("Which destinations are inside 10.0.0.0/16 and outside 10.0.3.0/24?")
        .text(
            r#"An address brings a packet to a machine. A **port**, a 16-bit number from 1 to 65 535, brings it to a program. A program asks the kernel for a **socket**, which it holds as a file descriptor like any open file, and does one of two things with it.

A server **binds** the socket to an address and a port, and **listens**. A listening socket is named by three things: protocol, local address, local port. `ss -tlnp` lists them: `-t` for TCP, `-l` for listening, `-n` for numbers in place of names, `-p` for the process.

```
$ ss -tlnp
State   Recv-Q  Send-Q  Local Address:Port   Peer Address:Port  Process
LISTEN  0       128           0.0.0.0:22          0.0.0.0:*
LISTEN  0       5           127.0.0.1:8000        0.0.0.0:*      users:(("python3",pid=4242,fd=3))
```

Without `sudo` the process is shown only for your own programs. Ports below 1024 are **privileged**: binding one takes root or the capability `CAP_NET_BIND_SERVICE`, and anyone else gets `Permission denied`.

A client **connects**. It needs a port of its own, and unless it asks for one the kernel picks a free **ephemeral port**, by default from 32768 to 60999 (`cat /proc/sys/net/ipv4/ip_local_port_range`).

A **connection** is then named by five things, the **five-tuple**: protocol, source address, source port, destination address, destination port. A connection does not use up the server's port. Every connection to port 22 has destination port 22, and the kernel tells them apart by the rest of the tuple:

```
$ ss -tn
State  Recv-Q  Send-Q  Local Address:Port    Peer Address:Port
ESTAB  0       0           10.0.3.17:22         10.0.3.40:51234
ESTAB  0       0           10.0.3.17:22         10.0.3.40:51240
ESTAB  0       0           10.0.3.17:47312    203.0.113.9:443
```

The first two are two ssh sessions from one machine, apart only in the client's port. The third was opened from here, and 47312 is this side's ephemeral port."#,
        )
        .number(
            "ports",
            "One client machine, with one address, opens TCP connections to one service at `10.0.3.17:5432`. With the default ephemeral range, 32768 to 60999, how many can be open at the same time?",
            28232.0,
            "connections",
            "Four of the five values are the same for all of them: TCP, the client's address, the server's address, port 5432. Only the source port can differ, and the range holds 60 999 − 32 768 + 1 = 28 232 ports. Widened to every unprivileged port, 1024 to 65535, it would hold 64 512.

The limit is for one pair of machines, not for the server: a second client address brings 28 232 more. That is how one server port carries hundreds of thousands of connections. The place that does run out of ports is a proxy or a NAT gateway, which is a single client address to everything behind it.",
        )
        .hint("Which of the five values can differ between two of these connections? Count both ends of the range.")
        .text(
            "**TCP** gives two programs a reliable stream of bytes in each direction. It opens with the **three-way handshake**:

1. the client sends **SYN** to the server's address and port;
2. the server's kernel answers **SYN-ACK**;
3. the client answers **ACK**, and both sides have a connection.

That is one round trip before the first byte of data. From then on every byte has a sequence number, the receiver **acknowledges** what has arrived, and the sender **retransmits** what is not acknowledged in time. So data arrives whole and in order, or the connection fails; it never arrives with a hole in it. Each side closes its direction with **FIN**, and a **RST** (reset) ends a connection at once.

Two things follow that surprise people:

- TCP is a stream, not a row of messages. One `send` of 1 000 bytes may arrive as two reads, and two sends as one. A protocol on top marks its own boundaries, as HTTP does with `Content-Length`;
- the kernel completes handshakes by itself and parks the new connections in the **accept queue** until the program calls `accept`. Its length is the **backlog** the program passed to `listen`, capped by `net.core.somaxconn`; it is the `Send-Q` of a `LISTEN` line. When a busy server lets the queue fill, new handshakes are dropped, and clients see slow connects and timeouts from a service that is running.

**UDP** is the other choice: single **datagrams**, each sent by itself, with no connection, no acknowledgement and no order. It adds a port number and a checksum to a packet, and nothing else.

HTTP/1.1 and HTTP/2, ssh, PostgreSQL and nearly every other database run on TCP. DNS runs mostly on UDP: one small question, one small answer. **QUIC**, which carries HTTP/3, runs on UDP and does its own handshake, acknowledgements and retransmission on top.",
        )
        .text(
            "The address a server binds to decides **who can connect**, because the kernel gives a new connection only to a listening socket whose address fits the packet's destination address:

- `127.0.0.1:8000`: only programs on the machine itself. A packet from outside never has 127.0.0.1 as its destination;
- `0.0.0.0:8000`: any address the machine has, so every interface, including ones added later;
- `10.0.3.17:8000`, one of the machine's own addresses: only connections made to that address, which in practice means those that come in through that interface.

The development server of the app you are reading this in binds to 127.0.0.1 on purpose: it is a tool for whoever works on the machine, and nothing outside may reach it. To use such a server from a laptop you carry the connection through ssh, as in the lesson on ssh, with `ssh -L 8000:127.0.0.1:8000 you@server`, or put a proxy in front of it. The app's real server goes a step further and refuses to start on `0.0.0.0`.

When a connection fails, the error says how far the first packet got:

- **Connection refused**, at once: the SYN reached the machine, no listening socket fits that address and port, and the kernel answered with a RST. The network is fine. The service is down, on another port, or bound to another address;
- a **timeout**: nothing came back. A firewall dropped the SYN without a word, or the route leads nowhere, or the machine is off. Linux sends the SYN again six times, doubling the wait each time, and gives up after about 127 seconds, so set a limit yourself: `curl --connect-timeout 5`, `nc -w 3`;
- **No route to host**: something reported that the machine cannot be reached. Most often the destination is on your own link and nobody answered the ARP question; some firewalls also reject with this message in place of dropping.",
        )
        .figure(
            fig("net-bind"),
            "A server with three interfaces, and three places to connect from. Press a client to try a connection. Then change the bind address, and switch the firewall on.",
        )
        .goal(
            "overlay",
            "Start the service so that the overlay peer can reach it and nothing else can: not the LAN, and not even a program on the machine that dials 127.0.0.1. Try all three clients to prove it.",
            fig("net-bind"),
            "self=no&lan=no&overlay=ok",
            "Bind to the overlay address, `100.101.7.42:8000`. The listening socket then fits only connections whose destination is that address. The LAN neighbour dials `192.168.1.20` and is refused. So is a local program that dials `127.0.0.1`, which misleads people who test on the server with `curl localhost` and conclude that the service is down.

Binding to `0.0.0.0` with the firewall on looks alike from the LAN, and is not the same: the neighbour now waits for a timeout where it had an instant refusal, and the machine itself still gets in. A service meant for one private network is best bound to that network's address, with the firewall as a second lock.",
        )
        .hint("Which bind address fits a packet sent to 100.101.7.42, and no packet sent to another address?")
        .text(
            "A **firewall** is a list of rules in the kernel that every packet passes before any socket is looked for. A rule can accept a packet, **drop** it (the sender gets a timeout) or **reject** it (the sender gets an error at once). `sudo nft list ruleset` prints the rules. A cloud machine usually has a second firewall outside it, in the provider's network, which no command on the machine can show.

**NAT**, network address translation, is the same machinery rewriting addresses. A home router replaces the private source address of every outgoing packet with its one public address and a port of its own choosing, remembers the pair, and translates the answers back. So a machine with a private address can open connections outwards, and nothing can open one inwards unless a port is forwarded on purpose.

A **container** has a network namespace of its own, as in the lesson on namespaces: its own interfaces, routes, ports and loopback. Docker joins it to the host with a **veth pair**, a virtual cable with two ends. One end is the container's `eth0`, with an address such as `172.17.0.2`. The other is plugged into a **bridge** on the host, `docker0`, a virtual switch that is also the containers' gateway at `172.17.0.1`. Traffic leaving for the outside is NATed to the host's address, and `-p 8000:8000` adds a rule that forwards the host's port 8000 to the container.

Two things follow for a model server in a container. Inside, it must bind `0.0.0.0`: bound to `127.0.0.1` it listens on the *container's* loopback, and the forwarded connection, which arrives at the container's `eth0`, finds nothing listening. And `-p 8000:8000` publishes on every interface of the host; write `-p 127.0.0.1:8000:8000` to keep the port to the host itself.",
        )
        .text(
            "Programs connect to addresses, and people type **names**. Before a connection starts the name is **resolved**: first in `/etc/hosts`, a file of fixed pairs, then by **DNS**, a question sent to the servers listed in `/etc/resolv.conf`. On Ubuntu that file names `127.0.0.53`, a local resolver that forwards for you, and `resolvectl status` shows the real servers behind it.

```
$ getent hosts gpu01
10.0.3.40       gpu01
$ dig +short storage.example.org
192.0.2.80
```

`getent hosts` resolves the way programs do, `/etc/hosts` included. `dig` asks DNS alone, so the two can disagree, and then `getent` is the one that shows what your program gets. (`dig` is often missing on a small server; `resolvectl query gpu01` asks the local resolver without it.) If a service answers by address and not by name, nothing is wrong with the service or the network: resolution is at fault, and `curl` says so with `Could not resolve host`. A short name such as `gpu01` often works only because `/etc/resolv.conf` has a `search` line that appends the cluster's domain, which your laptop does not have.

When one machine cannot reach a service on another, ask in this order and stop at the first failure:

```
getent hosts gpu01            # does the name give an address?
ping -c 3 10.0.3.40           # does the machine answer, and how long is a round trip?
traceroute 10.0.3.40          # if not: at which router does the path stop?
ss -tlnp                      # on the server: does anything listen, and on which address?
nc -zv 10.0.3.40 8000         # from the client: does a TCP connection open?
curl -v http://gpu01:8000/    # how far does a request get?
```

Mind what each one proves. `ping` uses ICMP, not TCP: an answer shows that the route works both ways and says nothing about any port, and silence may only mean that a firewall drops ICMP. `mtr` is `traceroute` repeated live. `nc -zv` opens a connection and closes it, and prints `succeeded!` or the error. In the output of `curl -v`, lines that start with `*` are its own steps (resolving, connecting, the TLS handshake), `>` is the request it sent and `<` the response. As a last resort, `sudo tcpdump -ni any port 8000` on the server prints each packet for that port as it arrives: SYNs coming in with no answer going out point to the server's own firewall, and no SYN at all means the fault lies before this machine.",
        )
        .multi(
            "diagnose",
            "From your laptop, `curl http://gpu01:8000/` fails. Tick every statement that is true.",
            &[
                "If the error is `Connection refused`, a packet reached gpu01 and an answer came back: the route works, and most likely nothing listens on that address and port.",
                "If `ss -tlnp` on gpu01 shows the service on `127.0.0.1:8000`, that alone explains a refusal from every other machine.",
                "If `ping gpu01` gets answers, port 8000 must be open.",
                "If `curl http://10.0.3.40:8000/` works and the name does not, the fault is in resolving the name, not in the service.",
                "If the connection times out, the service has crashed.",
            ],
            &[0, 1, 3],
            "A refusal is an answer, so the path there and back works. What is missing is a listener that fits, and a service bound to 127.0.0.1 is exactly that for every other machine. A name that fails where the address works is a fault in resolution: run `getent hosts gpu01` on the laptop.

The two false ones are the usual wrong turns. `ping` is ICMP and never touches a port, so it succeeds beside a closed or filtered one. And a crashed service leaves its port closed, which gives a refusal. A timeout means that no answer came back at all: look for a firewall, a wrong address or a broken route before you restart anything.",
        )
        .hint("For each error, ask how far the first packet got, and whether anything came back.")
        .text(
            "Two numbers describe a path through a network: how much it carries in a second, and how long one trip takes.

**Throughput.** Link speeds are in **bits** a second, with decimal prefixes, and files are in bytes. Divide by 8: 1 Gbit/s is at best 125 MB/s, 10 Gbit/s is 1.25 GB/s and 100 Gbit/s is 12.5 GB/s. The time to move a dataset is its size in bits over the rate. For 1 TB, which is 10¹² bytes or 8 × 10¹² bits:

- at 1 Gbit/s: 8 000 s, about 2 h 13 min;
- at 10 Gbit/s: 800 s, about 13 min;
- at 100 Gbit/s: 80 s.

A real transfer gets less than the link's rate. Headers take about 5% of an Ethernet link. The disks at either end may be slower than the link: 12.5 GB/s is more than most single NVMe drives can read. And the link is shared with other traffic.

**Latency.** A **round trip** is the time for a packet to go and its answer to come back, the `time=` that `ping` prints. Inside one datacentre it is about 0.2 ms. Between cities distance sets it: light in a glass fibre covers about 200 km in a millisecond, so a server 1 000 km away cannot answer in under 10 ms, and about 20 ms is usual across a few countries of Europe. A request that waits for its answer before the next one is sent pays a round trip every time, however fast the link.

One more number is the **MTU**, the largest packet a link carries: 1 500 bytes on ordinary Ethernet, printed by `ip link show eth0`. Cluster and storage networks often use **jumbo frames** of 9 000 bytes, a sixth of the packets for the same data, and every device on the path must agree: if one does not, small packets pass (a ping, the handshake) while full-sized ones vanish, and a transfer hangs just after it connects.",
        )
        .number(
            "trips",
            "A script reads 1 000 small objects from a store, one request after another, each waiting for its answer on a connection that is already open. The store is in another country, a round trip of 20 ms away. How many seconds go to waiting on the network alone?",
            20.0,
            "seconds",
            "1 000 × 20 ms = 20 s, whatever the speed of the link: there are no bytes queuing to be carried, only answers to wait for. With the store in the same datacentre, at 0.2 ms, the same loop waits 0.2 s. Had each request opened a fresh connection it would also pay the TCP handshake, one more round trip, and a TLS handshake, at least one more: 60 s.

This is why listing and opening thousands of small files on remote storage is slow. The cures are always the same: keep connections open, send requests in parallel, or pack many small objects into a few large ones, as a Parquet file does with rows.",
        )
        .hint("Each request costs one round trip. The size of the objects does not come into it.")
        .figure(
            fig("net-transfer"),
            "Sizes are decimal: 1 TB is 10¹² bytes. Set the data, the link, and the share of the link you really get. Under your link, the same data at the full rate of three common links.",
        )
        .goal(
            "hour",
            "A dataset of 10 TB has to reach the cluster within the hour. The link is 10 Gbit/s and you get 80% of it. Change what you must, and leave the data as it is.",
            fig("net-transfer").set("gb", 10_000).set("mbit", 10_000).set("percent", 80),
            "gb=10000&under=3600",
            "10 TB is 8 × 10¹³ bits. Moving them in 3 600 s takes 8 × 10¹³ ÷ 3 600 ≈ 22.2 Gbit/s of real throughput. The 10 Gbit/s link cannot do it even at 100%, which takes 8 000 s. A 25 Gbit/s link does it only at 90% or better, 40 Gbit/s needs 56%, and 100 Gbit/s needs 23%, at which point the disks are the limit and not the network. Sizing a link starts from this one division.",
        )
        .hint("Work out the rate first: the bits to move, divided by 3 600 seconds.")
        .text(
            "**What you can do now**

- Read `ip -br addr`: cut an address at its prefix, and give the network address, the broadcast address and the number of hosts.
- Say whether two addresses are on the same network, and predict from `ip route` which line a destination takes and where the packet goes next.
- Read `ss -tlnp`, and say from a bind address who can connect.
- Tell `Connection refused`, a timeout and `No route to host` apart, and walk from the name down to the port with `getent`, `ping`, `ss`, `nc` and `curl -v`.
- Turn a link speed and a round trip into the time a transfer, or a loop of requests, will take.

Next: reading `/proc` and `/sys`, asking the kernel what is going on.",
        )
}

/// A slider's value as a whole stop between `min` and `max`.
fn stop(value: f64, min: u32, max: u32) -> u32 {
    if value.is_nan() {
        return min;
    }
    (value.round().clamp(f64::from(min), f64::from(max))) as u32
}

/// A parameter as a whole number between `min` and `max`.
fn whole(spec: &FigureSpec, name: &str, default: u32, (min, max): (u32, u32)) -> u32 {
    u32::try_from(
        spec.whole(name, i64::from(default))
            .clamp(i64::from(min), i64::from(max)),
    )
    .unwrap_or(default)
}

/// `value` to at most `places` decimals, with no trailing zeros.
fn tidy(value: f64, places: usize) -> String {
    let text = format!("{value:.places$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

/// A pick whose options are worked out, not written down.
fn pick_of(id: &'static str, label: &str, options: &[String], chosen: usize) -> Control {
    let options: Vec<&str> = options.iter().map(String::as_str).collect();
    pick(id, label, &options, chosen)
}

/// A count of whole things, grouped in thousands.
fn count(value: f64) -> String {
    grouped(value.round().max(0.0) as u128)
}

// Addresses as 32-bit numbers.

/// The address `a.b.c.d` as its 32 bits.
const fn ip4(a: u8, b: u8, c: u8, d: u8) -> u32 {
    u32::from_be_bytes([a, b, c, d])
}

/// An address in dotted decimal.
fn dotted(address: u32) -> String {
    let [a, b, c, d] = address.to_be_bytes();
    format!("{a}.{b}.{c}.{d}")
}

/// A dotted decimal address as its 32 bits.
fn parsed(text: &str) -> Option<u32> {
    let mut bytes = [0_u8; 4];
    let mut parts = text.split('.');
    for byte in &mut bytes {
        *byte = parts.next()?.parse().ok()?;
    }
    parts.next().is_none().then(|| u32::from_be_bytes(bytes))
}

/// `prefix` ones from the top, then zeros.
fn netmask(prefix: u32) -> u32 {
    match prefix {
        0 => 0,
        32.. => u32::MAX,
        p => u32::MAX << (32 - p),
    }
}

/// The address with every host bit 0.
fn network_of(address: u32, prefix: u32) -> u32 {
    address & netmask(prefix)
}

/// The address with every host bit 1.
fn broadcast_of(address: u32, prefix: u32) -> u32 {
    address | !netmask(prefix)
}

/// How many addresses of a network can be given to machines: all but the
/// network and the broadcast address. A /31 is a link of two (RFC 3021)
/// and a /32 one address.
fn usable_hosts(prefix: u32) -> u64 {
    match prefix {
        32.. => 1,
        31 => 2,
        p => (1_u64 << (32 - p)) - 2,
    }
}

/// How many leading bits two addresses share: the longest prefix that has
/// both in one network.
fn shared_prefix(a: u32, b: u32) -> u32 {
    (a ^ b).leading_zeros()
}

/// Whether two addresses have the same first `prefix` bits.
fn same_network(a: u32, b: u32, prefix: u32) -> bool {
    (a ^ b) & netmask(prefix) == 0
}

// An address cut into network and host bits.

const FIRSTS: [u32; 4] = [
    ip4(10, 0, 3, 17),
    ip4(192, 168, 1, 130),
    ip4(172, 20, 5, 9),
    ip4(100, 101, 7, 42),
];

const SECONDS: [u32; 6] = [
    ip4(10, 0, 3, 200),
    ip4(10, 0, 12, 200),
    ip4(10, 1, 3, 17),
    ip4(192, 168, 1, 5),
    ip4(172, 31, 255, 254),
    ip4(100, 64, 0, 1),
];

/// The 32 bits of an address with a prefix length, and a second address
/// to test against its network.
#[derive(Clone, Debug)]
pub struct Cidr {
    address: u32,
    second: u32,
    prefix: u32,
}

impl Cidr {
    /// `addr` and `second` are dotted addresses, `prefix` the prefix
    /// length.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            address: parsed(spec.text("addr", "")).unwrap_or(FIRSTS[0]),
            second: parsed(spec.text("second", "")).unwrap_or(SECONDS[0]),
            prefix: whole(spec, "prefix", 24, (0, 32)),
        }
    }

    /// Where bit `i` is drawn (0 is the first, the most significant).
    fn bit_x(i: u32) -> f64 {
        4.0 + f64::from(i / 8) * 100.0 + f64::from(i % 8) * 11.5
    }

    /// Where the line between the network and the host bits is drawn.
    fn cut_x(&self) -> f64 {
        match self.prefix {
            0 => 2.0,
            32.. => 398.0,
            p if p.is_multiple_of(8) => Self::bit_x(p) - 4.0,
            p => Self::bit_x(p),
        }
    }

    fn inside(&self) -> bool {
        same_network(self.address, self.second, self.prefix)
    }

    fn hosts_text(&self) -> String {
        match self.prefix {
            32.. => "1: a single address".to_owned(),
            31 => "2: a point-to-point link".to_owned(),
            p => format!(
                "2{} − 2 = {}",
                superscript(32 - p),
                grouped(u128::from(usable_hosts(p)))
            ),
        }
    }

    /// One address as four numbers over its 32 bits. Bits of the network
    /// part that differ from `against` are marked.
    fn row(&self, svg: &mut Svg, top: f64, label: &str, address: u32, against: Option<u32>) {
        svg.text((4.0, top), "lf-small lf-muted", label);
        for (i, byte) in address.to_be_bytes().iter().enumerate() {
            let x = 4.0 + 100.0 * i as f64;
            svg.text(
                (x + 46.0, top + 16.0),
                "lf-mid lf-mono lf-bold",
                &byte.to_string(),
            );
            if i < 3 {
                svg.text((x + 96.0, top + 16.0), "lf-mid lf-mono lf-muted", ".");
            }
        }
        for i in 0..32_u32 {
            let shift = 31 - i;
            let x = Self::bit_x(i);
            let differs = against.is_some_and(|other| (other ^ address) >> shift & 1 == 1);
            let class = if i >= self.prefix {
                "lf-c4"
            } else if differs {
                "lf-fill-bad"
            } else {
                "lf-c1"
            };
            svg.rect((x + 0.75, top + 22.0, 10.0, 24.0), 2.0, class);
            svg.text(
                (x + 5.75, top + 38.5),
                "lf-mid lf-small lf-mono",
                if address >> shift & 1 == 1 { "1" } else { "0" },
            );
        }
        let cut = self.cut_x();
        svg.line((cut, top + 19.0), (cut, top + 49.0), "lf-accent-line");
    }
}

impl Figure for Cidr {
    fn size(&self) -> (u32, u32) {
        (400, 268)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        self.row(
            &mut svg,
            12.0,
            "an address: four numbers of eight bits each",
            self.address,
            None,
        );
        let host = 32 - self.prefix;
        svg.rect((4.0, 65.0, 10.0, 10.0), 2.0, "lf-c1");
        svg.text(
            (18.0, 74.0),
            "lf-small",
            &match self.prefix {
                0 => "network: no bits".to_owned(),
                p => format!("network: the first {}", counted(p as usize, "bit", "bits")),
            },
        );
        svg.rect((386.0, 65.0, 10.0, 10.0), 2.0, "lf-c4");
        svg.text(
            (382.0, 74.0),
            "lf-end lf-small",
            &match host {
                0 => "host: no bits".to_owned(),
                h => format!("host: the last {}", counted(h as usize, "bit", "bits")),
            },
        );
        self.row(
            &mut svg,
            92.0,
            "a second address; marked bits differ inside the network part",
            self.second,
            Some(self.address),
        );
        let (network, broadcast) = if self.prefix >= 31 {
            ("none".to_owned(), "none".to_owned())
        } else {
            (
                dotted(network_of(self.address, self.prefix)),
                dotted(broadcast_of(self.address, self.prefix)),
            )
        };
        let rows = [
            ("netmask", dotted(netmask(self.prefix))),
            ("network address", network),
            ("broadcast address", broadcast),
            ("usable hosts", self.hosts_text()),
        ];
        for (i, (label, value)) in rows.iter().enumerate() {
            let y = 164.0 + 22.0 * i as f64;
            svg.line((4.0, y - 15.0), (396.0, y - 15.0), "lf-rule");
            svg.text((8.0, y), "lf-muted", label);
            svg.text((392.0, y), "lf-end lf-mono lf-bold", value);
        }
        let second = dotted(self.second);
        if self.inside() {
            svg.text(
                (200.0, 256.0),
                "lf-mid lf-good",
                &format!("{second} is in the same network"),
            );
        } else {
            svg.text(
                (200.0, 256.0),
                "lf-mid lf-bad",
                &format!(
                    "{second} is outside, in {}/{}",
                    dotted(network_of(self.second, self.prefix)),
                    self.prefix
                ),
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let at =
            |list: &[u32], value: u32| list.iter().position(|a| *a == value).unwrap_or(usize::MAX);
        let firsts: Vec<String> = FIRSTS.iter().map(|a| dotted(*a)).collect();
        let seconds: Vec<String> = SECONDS.iter().map(|a| dotted(*a)).collect();
        vec![
            slider(
                "prefix",
                "Prefix length",
                (0.0, 32.0, 1.0),
                f64::from(self.prefix),
                format!("/{}", self.prefix),
            ),
            pick_of("addr", "Address", &firsts, at(&FIRSTS, self.address)),
            pick_of(
                "second",
                "Second address",
                &seconds,
                at(&SECONDS, self.second),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(prefix) = action.set("prefix") {
            self.prefix = stop(prefix, 0, 32);
        }
        if let Some(first) = action.picked("addr") {
            self.address = FIRSTS[first.min(FIRSTS.len() - 1)];
        }
        if let Some(second) = action.picked("second") {
            self.second = SECONDS[second.min(SECONDS.len() - 1)];
        }
    }

    fn readout(&self) -> String {
        let address = dotted(self.address);
        let mask = dotted(netmask(self.prefix));
        let cut = format!(
            "{address}/{} has {} and {}",
            self.prefix,
            counted(self.prefix as usize, "network bit", "network bits"),
            counted((32 - self.prefix) as usize, "host bit", "host bits")
        );
        let sums = match self.prefix {
            32.. => format!("netmask {mask}, one single address"),
            31 => format!(
                "netmask {mask}, a point-to-point link of 2 addresses with no network or broadcast address"
            ),
            p => format!(
                "netmask {mask}, network {}, broadcast {}, {} usable hosts",
                dotted(network_of(self.address, p)),
                dotted(broadcast_of(self.address, p)),
                grouped(u128::from(usable_hosts(p)))
            ),
        };
        let second = dotted(self.second);
        let verdict = if self.inside() {
            format!("{second} is in the same network.")
        } else {
            format!(
                "{second} is outside it; the longest prefix that holds both is /{}.",
                shared_prefix(self.address, self.second)
            )
        };
        format!("{cut}: {sums}. {verdict}")
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "prefix" => want.parse() == Ok(self.prefix),
            "hosts" => want.parse() == Ok(usable_hosts(self.prefix)),
            "same" => (want == "1") == self.inside(),
            "longest" => (want == "1") == (self.prefix == shared_prefix(self.address, self.second)),
            "addr" => parsed(want) == Some(self.address),
            "second" => parsed(want) == Some(self.second),
            "network" => parsed(want) == Some(network_of(self.address, self.prefix)),
            _ => false,
        })
    }
}

// A routing table searched for the longest match.

/// One line of a routing table.
#[derive(Clone, Copy, Debug)]
struct Route {
    /// Its name in a goal.
    key: &'static str,
    net: u32,
    prefix: u32,
    /// The gateway, or none for a network the machine is attached to.
    via: Option<u32>,
    dev: &'static str,
    /// The source address packets on this route are given.
    src: u32,
}

impl Route {
    fn holds(&self, destination: u32) -> bool {
        same_network(destination, self.net, self.prefix)
    }

    /// The destinations it covers, as `ip route` writes them.
    fn to(&self) -> String {
        if self.prefix == 0 {
            "default".to_owned()
        } else {
            format!("{}/{}", dotted(self.net), self.prefix)
        }
    }

    /// The line, as `ip route` starts it.
    fn head(&self) -> String {
        match self.via {
            Some(gateway) => format!("{} via {} dev {}", self.to(), dotted(gateway), self.dev),
            None => format!("{} dev {}", self.to(), self.dev),
        }
    }

    /// The line in short.
    fn line(&self) -> String {
        match self.via {
            Some(_) => self.head(),
            None => format!("{} scope link", self.head()),
        }
    }

    /// The test of `destination` against this line, in words.
    fn tested(&self, destination: u32) -> String {
        if self.prefix == 0 {
            return "/0 compares no bits: every destination matches".to_owned();
        }
        let cut = dotted(network_of(destination, self.prefix));
        if self.holds(destination) {
            format!(
                "{} cut to {} bits is {cut}: match",
                dotted(destination),
                self.prefix
            )
        } else {
            format!(
                "{} cut to {} bits is {cut}, not {}",
                dotted(destination),
                self.prefix,
                dotted(self.net)
            )
        }
    }
}

const EVERYWHERE: u32 = ip4(0, 0, 0, 0);
const MAIN_SRC: u32 = ip4(10, 0, 3, 17);
const STORAGE_SRC: u32 = ip4(192, 168, 50, 17);

/// The table of the lesson's node, in the order `ip route` prints it.
const ROUTES: [Route; 4] = [
    Route {
        key: "default",
        net: EVERYWHERE,
        prefix: 0,
        via: Some(ip4(10, 0, 3, 1)),
        dev: "eth0",
        src: MAIN_SRC,
    },
    Route {
        key: "site",
        net: ip4(10, 0, 0, 0),
        prefix: 16,
        via: Some(ip4(10, 0, 3, 254)),
        dev: "eth0",
        src: MAIN_SRC,
    },
    Route {
        key: "lan",
        net: ip4(10, 0, 3, 0),
        prefix: 24,
        via: None,
        dev: "eth0",
        src: MAIN_SRC,
    },
    Route {
        key: "storage",
        net: ip4(192, 168, 50, 0),
        prefix: 24,
        via: None,
        dev: "eth1",
        src: STORAGE_SRC,
    },
];

/// The line of `routes` a packet to `destination` takes: of those that
/// contain it, the one with the longest prefix.
fn lookup(routes: &[Route], destination: u32) -> Option<usize> {
    routes
        .iter()
        .enumerate()
        .filter(|(_, route)| route.holds(destination))
        .max_by_key(|(_, route)| route.prefix)
        .map(|(at, _)| at)
}

const DESTINATIONS: [u32; 3] = [
    ip4(10, 0, 3, 40),
    ip4(192, 168, 50, 20),
    ip4(203, 0, 113, 9),
];

/// A destination looked up in the routing table.
#[derive(Clone, Debug)]
pub struct Routing {
    destination: u32,
}

impl Routing {
    /// `dest` is the destination, dotted.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            destination: parsed(spec.text("dest", "")).unwrap_or(DESTINATIONS[0]),
        }
    }

    fn octet(&self, at: usize) -> u8 {
        self.destination.to_be_bytes()[at]
    }

    fn set_octet(&mut self, at: usize, value: f64) {
        let mut bytes = self.destination.to_be_bytes();
        bytes[at] = u8::try_from(stop(value, 0, 255)).unwrap_or(0);
        self.destination = u32::from_be_bytes(bytes);
    }

    fn route(&self) -> Option<&'static Route> {
        lookup(&ROUTES, self.destination).map(|at| &ROUTES[at])
    }

    fn matching(&self) -> usize {
        ROUTES.iter().filter(|r| r.holds(self.destination)).count()
    }

    /// The address the frame is sent to on the link: the gateway, or the
    /// destination itself when it is a neighbour.
    fn next_hop(&self) -> Option<u32> {
        self.route().map(|r| r.via.unwrap_or(self.destination))
    }
}

impl Figure for Routing {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let destination = dotted(self.destination);
        svg.text(
            (200.0, 20.0),
            "lf-mid lf-big",
            &format!("a packet to {destination}"),
        );
        let best = lookup(&ROUTES, self.destination);
        for (i, route) in ROUTES.iter().enumerate() {
            let y = 32.0 + 46.0 * i as f64;
            let matches = route.holds(self.destination);
            let wins = best == Some(i);
            let (class, status, tone) = match (wins, matches) {
                (true, _) => ("lf-fill-good", "longest match: wins", "lf-bold lf-good"),
                (false, true) => ("lf-c2", "matches, but shorter", ""),
                (false, false) => ("lf-box", "no match", "lf-muted"),
            };
            svg.rect((4.0, y, 392.0, 42.0), 6.0, class);
            svg.text((12.0, y + 17.0), "lf-small lf-mono lf-bold", &route.line());
            svg.text(
                (388.0, y + 17.0),
                &format!("lf-end lf-small {tone}"),
                status,
            );
            svg.text(
                (12.0, y + 33.0),
                if matches {
                    "lf-small"
                } else {
                    "lf-small lf-muted"
                },
                &route.tested(self.destination),
            );
        }
        svg.rect((4.0, 220.0, 392.0, 76.0), 6.0, "lf-soft");
        let Some(route) = self.route() else {
            svg.text(
                (200.0, 262.0),
                "lf-mid lf-bad",
                "no route: Network is unreachable",
            );
            return svg.done();
        };
        let src = dotted(route.src);
        let (hop, answer) = match route.via {
            Some(gateway) => {
                let gateway = dotted(gateway);
                (
                    format!("to the gateway {gateway}, out of {}", route.dev),
                    format!("via {gateway} dev {} src {src}", route.dev),
                )
            }
            None => (
                format!("straight to {destination}, a neighbour on {}", route.dev),
                format!("dev {} src {src}", route.dev),
            ),
        };
        svg.text((200.0, 239.0), "lf-mid lf-bold", &hop);
        svg.text(
            (200.0, 255.0),
            "lf-mid lf-small",
            &format!(
                "frame to the MAC of {} · from {src}",
                dotted(self.next_hop().unwrap_or(self.destination))
            ),
        );
        svg.text(
            (200.0, 273.0),
            "lf-mid lf-small lf-muted",
            &format!("what ip route get {destination} reports:"),
        );
        svg.text((200.0, 288.0), "lf-mid lf-small lf-mono", &answer);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let presets: Vec<String> = DESTINATIONS.iter().map(|a| dotted(*a)).collect();
        let chosen = DESTINATIONS
            .iter()
            .position(|a| *a == self.destination)
            .unwrap_or(usize::MAX);
        vec![
            pick_of("dest", "Destination", &presets, chosen),
            slider(
                "second",
                "Its second number",
                (0.0, 255.0, 1.0),
                f64::from(self.octet(1)),
                self.octet(1).to_string(),
            ),
            slider(
                "third",
                "Its third number",
                (0.0, 255.0, 1.0),
                f64::from(self.octet(2)),
                self.octet(2).to_string(),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(preset) = action.picked("dest") {
            self.destination = DESTINATIONS[preset.min(DESTINATIONS.len() - 1)];
        }
        if let Some(value) = action.set("second") {
            self.set_octet(1, value);
        }
        if let Some(value) = action.set("third") {
            self.set_octet(2, value);
        }
    }

    fn readout(&self) -> String {
        let destination = dotted(self.destination);
        let Some(route) = self.route() else {
            return format!("A packet to {destination} matches no route: Network is unreachable.");
        };
        let matched = if route.prefix == 0 {
            "matches only the default route".to_owned()
        } else {
            format!(
                "matches {} of the {} routes and the longest is {}",
                self.matching(),
                ROUTES.len(),
                route.to()
            )
        };
        let hop = match route.via {
            Some(gateway) => format!(
                "it goes to the gateway {} out of {}",
                dotted(gateway),
                route.dev
            ),
            None => format!(
                "it goes straight to its neighbour {destination} on {}",
                route.dev
            ),
        };
        format!(
            "A packet to {destination} {matched}, so {hop}, with source address {}.",
            dotted(route.src)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let route = self.route();
        all_wanted(goal, |key, want| match key {
            "route" => route.is_some_and(|r| r.key == want),
            "via" => route.is_some_and(|r| match r.via {
                Some(gateway) => parsed(want) == Some(gateway),
                None => want == "link",
            }),
            "dev" => route.is_some_and(|r| r.dev == want),
            "first" => want.parse() == Ok(self.octet(0)),
            "dest" => parsed(want) == Some(self.destination),
            "matches" => want.parse() == Ok(self.matching()),
            _ => false,
        })
    }
}

// A bind address, and who can connect.

/// How a connection attempt ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    Connected,
    Refused,
    Timeout,
}

impl Outcome {
    fn key(self) -> &'static str {
        match self {
            Self::Connected => "ok",
            Self::Refused => "refused",
            Self::Timeout => "timeout",
        }
    }
}

const LOOPBACK: u32 = ip4(127, 0, 0, 1);
const LAN: u32 = ip4(192, 168, 1, 20);
const OVERLAY: u32 = ip4(100, 101, 7, 42);
/// `0.0.0.0`: every address the machine has.
const ANY: u32 = ip4(0, 0, 0, 0);

/// The server's interfaces: name and address.
const FACES: [(&str, u32); 3] = [("lo", LOOPBACK), ("eth0", LAN), ("tailscale0", OVERLAY)];

/// The clients, each dialling the interface of the same row: its name in
/// a goal, in the drawing, in a sentence, and where it is.
const CLIENTS: [(&str, &str, &str, &str); 3] = [
    (
        "self",
        "the machine itself",
        "A program on the machine",
        "a local program",
    ),
    (
        "lan",
        "LAN neighbour",
        "The LAN neighbour",
        "at 192.168.1.31",
    ),
    (
        "overlay",
        "overlay peer",
        "The overlay peer",
        "at 100.90.4.7",
    ),
];

/// The row of the client whose packets the firewall can drop.
const LAN_ROW: usize = 1;

/// What the service can be bound to: its name in a goal, and the address
/// (none when it is stopped).
const BINDS: [(&str, Option<u32>); 5] = [
    ("stopped", None),
    ("loopback", Some(LOOPBACK)),
    ("any", Some(ANY)),
    ("lan", Some(LAN)),
    ("overlay", Some(OVERLAY)),
];

/// Whether a socket listening on `bound` takes a connection made to
/// `destination`: the kernel's rule, an exact address or the wildcard.
fn fits(bound: Option<u32>, destination: u32) -> bool {
    bound.is_some_and(|address| address == ANY || address == destination)
}

/// How a connection to `destination` ends: a dropped SYN is never
/// answered; one that arrives is accepted by a socket that fits, or reset.
fn attempt(bound: Option<u32>, dropped: bool, destination: u32) -> Outcome {
    if dropped {
        Outcome::Timeout
    } else if fits(bound, destination) {
        Outcome::Connected
    } else {
        Outcome::Refused
    }
}

/// A server with three interfaces, a service bound to one address or to
/// all, and three clients to connect from.
#[derive(Clone, Debug)]
pub struct Bind {
    /// Which of [`BINDS`].
    bind: usize,
    port: u32,
    /// The firewall drops packets for the port that arrive on eth0.
    firewall: bool,
    /// How each client's last attempt ended, since the last change.
    tried: [Option<Outcome>; 3],
    last: Option<usize>,
}

impl Bind {
    /// `bind` is `stopped`, `loopback`, `any`, `lan` or `overlay`; `port`
    /// the port; `firewall` whether the LAN's packets are dropped.
    pub fn new(spec: &FigureSpec) -> Self {
        let wanted = spec.text("bind", "loopback");
        Self {
            bind: BINDS
                .iter()
                .position(|(key, _)| *key == wanted)
                .unwrap_or(1),
            port: whole(spec, "port", 8000, (1024, 9999)),
            firewall: spec.flag("firewall"),
            tried: [None; 3],
            last: None,
        }
    }

    fn bound(&self) -> Option<u32> {
        BINDS[self.bind].1
    }

    /// The address and port the service listens on.
    fn listening(&self) -> Option<String> {
        self.bound()
            .map(|address| format!("{}:{}", dotted(address), self.port))
    }

    fn dropped(&self, client: usize) -> bool {
        self.firewall && client == LAN_ROW
    }

    fn connect(&mut self, client: usize) {
        let outcome = attempt(self.bound(), self.dropped(client), FACES[client].1);
        self.tried[client] = Some(outcome);
        self.last = Some(client);
    }

    /// A new situation: earlier attempts say nothing about it.
    fn forget(&mut self) {
        self.tried = [None; 3];
        self.last = None;
    }

    fn draw_client(&self, svg: &mut Svg, row: usize) {
        let (key, name, _, place) = CLIENTS[row];
        let top = 36.0 + 76.0 * row as f64;
        let mid = top + 26.0;
        let dialled = format!("{}:{}", dotted(FACES[row].1), self.port);
        let tried = self.tried[row];
        let fill = match tried {
            None => "lf-bit",
            Some(Outcome::Connected) => "lf-fill-good",
            Some(Outcome::Refused) => "lf-fill-bad",
            Some(Outcome::Timeout) => "lf-fill-warn",
        };
        let class = if self.last == Some(row) {
            format!("{fill} lf-flash")
        } else {
            fill.to_owned()
        };
        svg.hit(
            &format!("client:{key}"),
            &format!("Connect from {name} to {dialled}"),
            |s| {
                s.rect((4.0, top, 136.0, 52.0), 6.0, &class);
                s.text((12.0, top + 16.0), "lf-small lf-bold", name);
                s.text((12.0, top + 31.0), "lf-small lf-muted", place);
                s.text(
                    (12.0, top + 45.0),
                    "lf-small lf-mono",
                    &format!("→ {dialled}"),
                );
            },
        );
        let blocked = self.dropped(row);
        // The packet stops at the firewall, or reaches the interface.
        let end = if blocked { 187.0 } else { 209.0 };
        let (line, word, tone) = match tried {
            None => ("lf-line lf-thin lf-dash", "", ""),
            Some(Outcome::Connected) => ("lf-good-line", "connected", "lf-good"),
            Some(Outcome::Refused) => ("lf-bad-line", "refused", "lf-bad"),
            Some(Outcome::Timeout) => ("lf-line lf-dash", "timeout", "lf-warn"),
        };
        svg.arrow((143.0, mid), (end, mid), line);
        if !word.is_empty() {
            svg.text(
                ((143.0 + end) / 2.0, mid - 7.0),
                &format!("lf-mid lf-small {tone}"),
                word,
            );
        }
        if blocked {
            svg.rect((190.0, top + 4.0, 8.0, 44.0), 2.0, "lf-fill-warn");
            svg.text((166.0, mid + 17.0), "lf-mid lf-small lf-warn", "firewall");
        }
    }

    fn draw_server(&self, svg: &mut Svg) {
        svg.rect((206.0, 24.0, 192.0, 228.0), 8.0, "lf-box");
        let bound = self.bound();
        for (row, (name, address)) in FACES.iter().enumerate() {
            let top = 36.0 + 76.0 * row as f64;
            let open = fits(bound, *address);
            svg.rect(
                (212.0, top, 90.0, 52.0),
                6.0,
                if open { "lf-c2" } else { "lf-soft" },
            );
            svg.text((218.0, top + 16.0), "lf-small lf-bold", name);
            svg.text((218.0, top + 31.0), "lf-small lf-mono", &dotted(*address));
            svg.text(
                (218.0, top + 45.0),
                if open {
                    "lf-small lf-good"
                } else {
                    "lf-small lf-muted"
                },
                if open { "listening" } else { "not listening" },
            );
            if open {
                // Each interface reaches the service at its own height.
                let at = 120.0 + 18.0 * row as f64;
                svg.wire((302.0, top + 26.0), (324.0, at), "lf-live");
            }
        }
        let running = bound.is_some();
        svg.rect(
            (324.0, 100.0, 68.0, 76.0),
            6.0,
            if running { "lf-c5" } else { "lf-soft" },
        );
        svg.text((358.0, 122.0), "lf-mid lf-small lf-bold", "service");
        if running {
            svg.text((358.0, 139.0), "lf-mid lf-small lf-mono", "python3");
            svg.text((358.0, 156.0), "lf-mid lf-small lf-muted", "pid 4242");
        } else {
            svg.text((358.0, 142.0), "lf-mid lf-small lf-bad", "stopped");
        }
    }
}

impl Figure for Bind {
    fn size(&self) -> (u32, u32) {
        (400, 312)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (72.0, 16.0),
            "lf-mid lf-small lf-muted",
            "press a client to connect",
        );
        svg.text(
            (302.0, 16.0),
            "lf-mid lf-small lf-muted",
            "the server and its interfaces",
        );
        self.draw_server(&mut svg);
        for row in 0..CLIENTS.len() {
            self.draw_client(&mut svg, row);
        }
        svg.text(
            (4.0, 270.0),
            "lf-small lf-muted",
            "what ss -tlnp prints on the server:",
        );
        match self.listening() {
            Some(listening) => {
                svg.text(
                    (4.0, 286.0),
                    "lf-small lf-mono",
                    &format!("LISTEN 0   5   {listening}   0.0.0.0:*"),
                );
                svg.text(
                    (4.0, 302.0),
                    "lf-small lf-mono",
                    "users:((\"python3\",pid=4242,fd=3))",
                );
            }
            None => {
                svg.text(
                    (4.0, 286.0),
                    "lf-small",
                    &format!("no line for port {}: nothing listens", self.port),
                );
            }
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let options: Vec<String> = BINDS
            .iter()
            .map(|(key, address)| match address {
                Some(address) => format!("{}:{}", dotted(*address), self.port),
                None => (*key).to_owned(),
            })
            .collect();
        vec![
            pick_of("bind", "The service listens on", &options, self.bind),
            toggle(
                "firewall",
                &format!("Firewall drops port {} on eth0", self.port),
                self.firewall,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(bind) = action.picked("bind") {
            self.bind = bind.min(BINDS.len() - 1);
            self.forget();
        }
        if action.pressed() == Some("firewall") {
            self.firewall = !self.firewall;
            self.forget();
        }
        if let Some(key) = action.hit("client:")
            && let Some(client) = CLIENTS.iter().position(|c| c.0 == key)
        {
            self.connect(client);
        }
    }

    fn readout(&self) -> String {
        let mut out = match (self.listening(), self.bound()) {
            (Some(listening), Some(ANY)) => format!(
                "The service listens on {listening}, which fits a connection to any of the machine's addresses."
            ),
            (Some(listening), Some(address)) => format!(
                "The service listens on {listening}, which fits only connections made to {}.",
                dotted(address)
            ),
            _ => format!(
                "The service is stopped: nothing listens on port {}.",
                self.port
            ),
        };
        if self.firewall {
            out.push_str(&format!(
                " The firewall drops packets for port {} that arrive on eth0.",
                self.port
            ));
        }
        match self.last.and_then(|row| Some((row, self.tried[row]?))) {
            Some((row, outcome)) => {
                let ended = match outcome {
                    Outcome::Connected => {
                        "connected: a listening socket fits, and the handshake completed"
                    }
                    Outcome::Refused => {
                        "was refused: the SYN arrived, no listening socket fits it, and the kernel answered with a reset"
                    }
                    Outcome::Timeout => {
                        "timed out: the firewall dropped the SYN and nothing came back"
                    }
                };
                out.push_str(&format!(
                    " {} dialled {}:{} and {ended}.",
                    CLIENTS[row].2,
                    dotted(FACES[row].1),
                    self.port
                ));
            }
            None => out.push_str(" No client has tried yet."),
        }
        out
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| {
            if let Some(row) = CLIENTS.iter().position(|c| c.0 == key) {
                return match (self.tried[row], want) {
                    (None, "untried") => true,
                    (Some(outcome), "no") => outcome != Outcome::Connected,
                    (Some(outcome), _) => outcome.key() == want,
                    (None, _) => false,
                };
            }
            match key {
                "bind" => BINDS[self.bind].0 == want,
                "firewall" => (want == "1") == self.firewall,
                _ => false,
            }
        })
    }
}

// The time a transfer takes.

/// The sizes the slider stops at, in GB (10⁹ bytes).
const SIZES_GB: [u32; 19] = [
    1, 2, 5, 10, 20, 50, 100, 200, 500, 1_000, 2_000, 5_000, 10_000, 20_000, 50_000, 100_000,
    200_000, 500_000, 1_000_000,
];

/// The link speeds the slider stops at, in Mbit/s: the common Ethernet
/// rates.
const SPEEDS_MBIT: [u32; 9] = [
    100, 1_000, 2_500, 10_000, 25_000, 40_000, 100_000, 200_000, 400_000,
];

/// The links a transfer is compared with, in Mbit/s.
const LANDMARKS_MBIT: [u32; 3] = [1_000, 10_000, 100_000];

/// The seconds it takes to move `gb` gigabytes (10⁹ bytes each) over a
/// link of `mbit` Mbit/s of which `percent` is really got.
fn transfer_seconds(gb: u32, mbit: u32, percent: u32) -> f64 {
    let bits = f64::from(gb) * 8e9;
    let rate = f64::from(mbit) * 1e6 * f64::from(percent) / 100.0;
    bits / rate
}

/// A size in decimal units: "500 GB", "10 TB", "1 PB".
fn size_text(gb: u32) -> String {
    match gb {
        1_000_000.. => format!("{} PB", tidy(f64::from(gb) / 1e6, 1)),
        1_000.. => format!("{} TB", tidy(f64::from(gb) / 1e3, 1)),
        _ => format!("{gb} GB"),
    }
}

/// A link speed: "100 Mbit/s", "2.5 Gbit/s".
fn speed_text(mbit: u32) -> String {
    if mbit < 1_000 {
        format!("{mbit} Mbit/s")
    } else {
        format!("{} Gbit/s", tidy(f64::from(mbit) / 1e3, 1))
    }
}

/// Bytes a second in decimal units: "625 kB/s", "125 MB/s", "1.25 GB/s".
fn rate_text(bytes_per_second: f64) -> String {
    if bytes_per_second >= 1e9 {
        format!("{} GB/s", tidy(bytes_per_second / 1e9, 2))
    } else if bytes_per_second >= 1e6 {
        format!("{} MB/s", tidy(bytes_per_second / 1e6, 1))
    } else {
        format!("{} kB/s", tidy(bytes_per_second / 1e3, 0))
    }
}

/// A length of time as people say it, to its two largest units:
/// "80 s", "13 min 20 s", "2 h 13 min", "9 days 6 h", "50.7 years".
fn span(seconds: f64) -> String {
    if seconds < 1.0 {
        return format!("{} s", tidy(seconds, 2));
    }
    if seconds < 120.0 {
        return format!("{} s", tidy(seconds, 1));
    }
    let whole = seconds.round() as u64;
    let two = |big: u64, big_unit: &str, small: u64, small_unit: &str| {
        if small == 0 {
            format!("{big} {big_unit}")
        } else {
            format!("{big} {big_unit} {small} {small_unit}")
        }
    };
    let days = whole / 86_400;
    if whole < 7_200 {
        two(whole / 60, "min", whole % 60, "s")
    } else if whole < 172_800 {
        two(whole / 3_600, "h", whole % 3_600 / 60, "min")
    } else if days < 60 {
        two(days, "days", whole % 86_400 / 3_600, "h")
    } else if days < 730 {
        format!("{days} days")
    } else {
        format!("{} years", tidy(seconds / (365.25 * 86_400.0), 1))
    }
}

/// A dataset, a link, the share of the link really got, and the time the
/// transfer takes.
#[derive(Clone, Debug)]
pub struct Transfer {
    /// Which of [`SIZES_GB`].
    size: usize,
    /// Which of [`SPEEDS_MBIT`].
    speed: usize,
    percent: u32,
}

impl Transfer {
    /// `gb` is the size in GB and `mbit` the link in Mbit/s (the nearest
    /// stop of each slider is taken), `percent` the share of the link.
    pub fn new(spec: &FigureSpec) -> Self {
        let nearest = |stops: &[u32], want: i64| {
            stops
                .iter()
                .enumerate()
                .min_by_key(|(_, stop)| (i64::from(**stop) - want).abs())
                .map_or(0, |(at, _)| at)
        };
        Self {
            size: nearest(&SIZES_GB, spec.whole("gb", 1_000)),
            speed: nearest(&SPEEDS_MBIT, spec.whole("mbit", 1_000)),
            percent: whole(spec, "percent", 100, (5, 100)) / 5 * 5,
        }
    }

    fn gb(&self) -> u32 {
        SIZES_GB[self.size]
    }

    fn mbit(&self) -> u32 {
        SPEEDS_MBIT[self.speed]
    }

    fn seconds(&self) -> f64 {
        transfer_seconds(self.gb(), self.mbit(), self.percent)
    }

    /// The rate really got, in Mbit/s.
    fn real_mbit(&self) -> f64 {
        f64::from(self.mbit()) * f64::from(self.percent) / 100.0
    }

    /// The time, with the seconds in front when it is long.
    fn time_text(&self) -> String {
        let seconds = self.seconds();
        if seconds < 120.0 {
            span(seconds)
        } else {
            format!("{} s = {}", count(seconds), span(seconds))
        }
    }
}

impl Figure for Transfer {
    fn size(&self) -> (u32, u32) {
        (400, 244)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (200.0, 14.0),
            "lf-mid lf-small lf-muted",
            "time = size in bits ÷ (link speed × the share you get)",
        );
        svg.text(
            (200.0, 34.0),
            "lf-mid",
            &format!(
                "{} = {} Gbit to move",
                size_text(self.gb()),
                grouped(u128::from(self.gb()) * 8)
            ),
        );
        svg.text(
            (200.0, 52.0),
            "lf-mid",
            &format!(
                "{} × {}% = {} Gbit/s = {}",
                speed_text(self.mbit()),
                self.percent,
                tidy(self.real_mbit() / 1e3, 3),
                rate_text(self.real_mbit() * 1e6 / 8.0)
            ),
        );
        svg.text((200.0, 80.0), "lf-mid lf-big", &self.time_text());
        // One second to one year, each decade the same width.
        let (left, decade) = (80.0, 40.0);
        let at = |seconds: f64| left + seconds.max(1.0).log10().min(7.5) * decade;
        let marks = [
            (1.0, "1 s"),
            (60.0, "1 min"),
            (3_600.0, "1 h"),
            (86_400.0, "1 day"),
            (2_592_000.0, "30 days"),
            (31_557_600.0, "1 year"),
        ];
        for (seconds, label) in marks {
            let x = at(seconds);
            svg.line((x, 94.0), (x, 200.0), "lf-rule");
            svg.text((x, 214.0), "lf-mid lf-small lf-muted", label);
        }
        let mut rows = vec![("this link".to_owned(), self.seconds(), true)];
        for mbit in LANDMARKS_MBIT {
            rows.push((
                speed_text(mbit),
                transfer_seconds(self.gb(), mbit, 100),
                false,
            ));
        }
        for (i, (label, seconds, mine)) in rows.iter().enumerate() {
            let y = 100.0 + 26.0 * i as f64;
            svg.text(
                (4.0, y + 12.0),
                if *mine {
                    "lf-small lf-bold"
                } else {
                    "lf-small lf-muted"
                },
                label,
            );
            let end = at(*seconds).max(left + 2.0);
            svg.rect(
                (left, y, end - left, 16.0),
                3.0,
                if *mine { "lf-fill-accent" } else { "lf-c2" },
            );
            let weight = if *mine { " lf-bold" } else { "" };
            if end < 250.0 {
                svg.text(
                    (end + 5.0, y + 12.0),
                    &format!("lf-small{weight}"),
                    &span(*seconds),
                );
            } else {
                svg.text(
                    (end - 5.0, y + 12.0),
                    &format!("lf-end lf-small{weight}"),
                    &span(*seconds),
                );
            }
        }
        svg.text(
            (200.0, 236.0),
            "lf-mid lf-small lf-muted",
            "under this link: the same data at the full rate of three links",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "size",
                "Data",
                (0.0, (SIZES_GB.len() - 1) as f64, 1.0),
                self.size as f64,
                size_text(self.gb()),
            ),
            slider(
                "speed",
                "Link",
                (0.0, (SPEEDS_MBIT.len() - 1) as f64, 1.0),
                self.speed as f64,
                speed_text(self.mbit()),
            ),
            slider(
                "share",
                "Share of the link you get",
                (5.0, 100.0, 5.0),
                f64::from(self.percent),
                format!("{}%", self.percent),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(size) = action.set("size") {
            self.size = stop(size, 0, SIZES_GB.len() as u32 - 1) as usize;
        }
        if let Some(speed) = action.set("speed") {
            self.speed = stop(speed, 0, SPEEDS_MBIT.len() as u32 - 1) as usize;
        }
        if let Some(share) = action.set("share") {
            self.percent = stop(share / 5.0, 1, 20) * 5;
        }
    }

    fn readout(&self) -> String {
        let [one, ten, hundred] =
            LANDMARKS_MBIT.map(|mbit| span(transfer_seconds(self.gb(), mbit, 100)));
        format!(
            "{} over {} at {}% moves {} and takes {}. At the full rate of a link, the same data takes {one} at 1 Gbit/s, {ten} at 10 Gbit/s and {hundred} at 100 Gbit/s.",
            size_text(self.gb()),
            speed_text(self.mbit()),
            self.percent,
            rate_text(self.real_mbit() * 1e6 / 8.0),
            self.time_text()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let seconds = self.seconds();
        let bound = |want: &str| want.parse::<f64>().ok();
        all_wanted(goal, |key, want| match key {
            "gb" => want.parse() == Ok(self.gb()),
            "mbit" => want.parse() == Ok(self.mbit()),
            "percent" => want.parse() == Ok(self.percent),
            "under" => bound(want).is_some_and(|limit| seconds < limit),
            "over" => bound(want).is_some_and(|limit| seconds > limit),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use learn_types::{Answer, Step};

    use super::*;

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    fn set(id: &str, value: f64) -> Action {
        Action::Set(id.to_owned(), value)
    }

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    fn ip(text: &str) -> u32 {
        parsed(text).unwrap_or_else(|| panic!("{text} is not an address"))
    }

    /// The number a question of the lesson asks for.
    fn asked(lesson: &Lesson, key: &str) -> f64 {
        let id = format!("linux.network.{key}");
        match lesson.questions().find(|q| q.id == id).map(|q| &q.answer) {
            Some(Answer::Number { value, .. }) => *value,
            other => panic!("{key} is not a number: {other:?}"),
        }
    }

    /// The figure and the goal of a goal question of the lesson.
    fn goal(lesson: &Lesson, key: &str) -> (Box<dyn Figure>, String) {
        let id = format!("linux.network.{key}");
        let question = lesson
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {key}"));
        let Answer::Goal { goal } = &question.answer else {
            panic!("{key} is not a goal");
        };
        let spec = question.figure.as_ref().expect("a goal has a figure");
        (figure(spec).expect("the figure exists"), goal.clone())
    }

    /// Every word of the lesson: its texts, captions, questions, options,
    /// explanations and hints.
    fn words(lesson: &Lesson) -> String {
        let mut all = String::new();
        for step in &lesson.steps {
            match step {
                Step::Text { body } | Step::Do { body } => all.push_str(body),
                Step::Figure { caption, .. } => all.push_str(caption),
                Step::Question(q) => {
                    for part in [&q.prompt, &q.explain, &q.hint] {
                        all.push_str(part);
                        all.push('\n');
                    }
                    if let Answer::Choice { options, .. } | Answer::Multi { options, .. } =
                        &q.answer
                    {
                        all.push_str(&options.join("\n"));
                    }
                }
            }
            all.push('\n');
        }
        all
    }

    #[test]
    fn an_address_is_a_32_bit_number() {
        assert_eq!(ip("10.0.3.17"), 0x0A00_0311);
        assert_eq!(dotted(0x0A00_0311), "10.0.3.17");
        assert_eq!(parsed("10.0.3"), None);
        assert_eq!(parsed("10.0.3.256"), None);
        assert_eq!(parsed("10.0.3.17.1"), None);

        // The lesson's /24.
        let a = ip("10.0.3.17");
        assert_eq!(dotted(netmask(24)), "255.255.255.0");
        assert_eq!(dotted(network_of(a, 24)), "10.0.3.0");
        assert_eq!(dotted(broadcast_of(a, 24)), "10.0.3.255");
        assert_eq!(usable_hosts(24), 254);

        // A /22 cuts the third octet: the network is not 10.0.3.0.
        assert_eq!(dotted(network_of(a, 22)), "10.0.0.0");
        assert_eq!(dotted(broadcast_of(a, 22)), "10.0.3.255");
        assert_eq!(usable_hosts(22), 1022);

        // A /26: 62 hosts, four of them in the old /24.
        assert_eq!(usable_hosts(26), 62);
        assert_eq!(dotted(netmask(26)), "255.255.255.192");
        assert_eq!(dotted(network_of(a, 26)), "10.0.3.0");
        assert_eq!(dotted(broadcast_of(a, 26)), "10.0.3.63");
        let starts: Vec<u32> = (0..=255_u32)
            .map(|last| network_of(ip("10.0.3.0") + last, 26) & 0xFF)
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        assert_eq!(starts, [0, 64, 128, 192]);

        // The ends of the mask.
        assert_eq!((netmask(0), netmask(32)), (0, u32::MAX));
        assert_eq!(
            (usable_hosts(30), usable_hosts(31), usable_hosts(32)),
            (2, 2, 1)
        );
        assert_eq!(usable_hosts(0), (1 << 32) - 2);
    }

    #[test]
    fn two_addresses_share_their_leading_bits() {
        let (a, b) = (ip("10.0.3.17"), ip("10.0.12.200"));
        assert!(same_network(a, b, 20) && !same_network(a, b, 21));
        assert_eq!(shared_prefix(a, b), 20);
        assert_eq!(dotted(network_of(a, 20)), "10.0.0.0");
        assert_eq!(dotted(broadcast_of(a, 20)), "10.0.15.255");
        assert_eq!(dotted(network_of(a, 21)), "10.0.0.0");
        assert_eq!(dotted(network_of(b, 21)), "10.0.8.0");

        // The ranges the lesson names, by their ends.
        assert_eq!(dotted(broadcast_of(ip("172.16.0.0"), 12)), "172.31.255.255");
        assert!(!same_network(ip("172.32.0.1"), ip("172.16.0.0"), 12));
        assert_eq!(
            dotted(broadcast_of(ip("100.64.0.0"), 10)),
            "100.127.255.255"
        );
        assert!(same_network(OVERLAY, ip("100.64.0.0"), 10));
        assert!(same_network(ip("100.90.4.7"), ip("100.64.0.0"), 10));
        assert!(same_network(LAN, ip("192.168.0.0"), 16));
        assert!(same_network(ip("192.168.1.31"), LAN, 24));
        for documentation in ["192.0.2.80", "203.0.113.9"] {
            let address = ip(documentation);
            assert!(
                same_network(address, ip("192.0.2.0"), 24)
                    || same_network(address, ip("203.0.113.0"), 24)
            );
        }
        // The pairs the figure offers that land on a private range.
        assert_eq!(shared_prefix(ip("172.20.5.9"), ip("172.31.255.254")), 12);
        assert_eq!(shared_prefix(ip("100.101.7.42"), ip("100.64.0.1")), 10);
        assert_eq!(shared_prefix(ip("10.0.3.17"), ip("10.0.3.200")), 24);
        assert_eq!(shared_prefix(ip("10.0.3.17"), ip("10.1.3.17")), 15);
        assert_eq!(shared_prefix(ip("10.0.3.17"), ip("192.168.1.5")), 0);
    }

    #[test]
    fn the_link_local_address_comes_from_the_mac() {
        // The lesson's eth0: 00:00:5e:00:53:17, a documentation MAC. Its
        // IPv6 link-local address flips the second-lowest bit of the first
        // byte and puts ff:fe in the middle.
        let mac = [0x00_u8, 0x00, 0x5e, 0x00, 0x53, 0x17];
        let id = [
            mac[0] ^ 0x02,
            mac[1],
            mac[2],
            0xff,
            0xfe,
            mac[3],
            mac[4],
            mac[5],
        ];
        let groups: Vec<String> = id
            .chunks(2)
            .map(|pair| format!("{:x}", u16::from_be_bytes([pair[0], pair[1]])))
            .collect();
        let address = format!("fe80::{}/64", groups.join(":"));
        assert_eq!(address, "fe80::200:5eff:fe00:5317/64");
        let text = words(&lesson());
        assert!(text.contains(&address));
        assert!(text.contains("00:00:5e:00:53:17"));
    }

    #[test]
    fn the_cidr_figure_follows_its_controls() {
        let mut f = Cidr::new(&fig("net-cidr"));
        assert_eq!(f.size(), (400, 268));
        assert!(f.reached("prefix=24&hosts=254&same=1&network=10.0.3.0&longest=1"));
        let readout = f.readout();
        assert!(
            readout.starts_with("10.0.3.17/24 has 24 network bits and 8 host bits: netmask 255.255.255.0, network 10.0.3.0, broadcast 10.0.3.255, 254 usable hosts."),
            "{readout}"
        );
        assert!(readout.ends_with("10.0.3.200 is in the same network."));
        let drawn = f.draw();
        for part in [
            "255.255.255.0",
            "10.0.3.255",
            "2⁸ − 2 = 254",
            "network: the first 24 bits",
            "host: the last 8 bits",
            "10.0.3.200 is in the same network",
        ] {
            assert!(drawn.contains(part), "{part}");
        }
        // 32 bits of each address, none marked as differing.
        assert_eq!(drawn.matches("lf-c1").count(), 24 * 2 + 1);
        assert_eq!(drawn.matches("lf-c4").count(), 8 * 2 + 1);
        assert!(!drawn.contains("lf-fill-bad"));

        f.act(&set("prefix", 26.0));
        assert!(f.reached("hosts=62&same=0"));
        assert!(f.draw().contains("10.0.3.200 is outside, in 10.0.3.192/26"));
        // The two bits that tell the addresses apart under a /26.
        assert_eq!(f.draw().matches("lf-fill-bad").count(), 2);

        f.act(&choose("second", 1));
        f.act(&set("prefix", 20.0));
        assert!(f.reached("longest=1&same=1&second=10.0.12.200&network=10.0.0.0"));
        f.act(&set("prefix", 21.0));
        assert!(f.reached("longest=0&same=0"));
        assert!(
            f.readout()
                .ends_with("10.0.12.200 is outside it; the longest prefix that holds both is /20.")
        );

        f.act(&choose("addr", 2));
        f.act(&choose("second", 4));
        f.act(&set("prefix", 12.0));
        assert!(f.reached("longest=1&network=172.16.0.0&addr=172.20.5.9"));

        // The ends: no network bits, and no host bits.
        f.act(&set("prefix", 0.0));
        assert!(f.draw().contains("network: no bits"));
        assert!(f.draw().contains("4\u{202f}294\u{202f}967\u{202f}294"));
        f.act(&set("prefix", 1.0));
        assert!(f.draw().contains("network: the first 1 bit<"));
        f.act(&set("prefix", 31.0));
        assert!(f.draw().contains("point-to-point") && f.readout().contains("point-to-point"));
        f.act(&set("prefix", 99.0));
        assert!(f.reached("prefix=32&hosts=1"));
        assert!(f.draw().contains("host: no bits"));
        assert!(f.readout().contains("one single address"));

        let started = Cidr::new(
            &fig("net-cidr")
                .set("addr", "192.168.1.130")
                .set("second", "192.168.1.5")
                .set("prefix", 25),
        );
        assert!(started.reached("addr=192.168.1.130&network=192.168.1.128&same=0&hosts=126"));
    }

    #[test]
    fn the_longest_prefix_wins() {
        let key = |destination: &str| lookup(&ROUTES, ip(destination)).map(|at| ROUTES[at].key);
        assert_eq!(key("10.0.3.40"), Some("lan"));
        assert_eq!(key("10.0.7.9"), Some("site"));
        assert_eq!(key("10.0.7.40"), Some("site"));
        assert_eq!(key("10.1.7.40"), Some("default"));
        assert_eq!(key("192.168.50.20"), Some("storage"));
        assert_eq!(key("192.168.51.20"), Some("default"));
        assert_eq!(key("203.0.113.9"), Some("default"));
        // Without a default route some destinations have no route at all.
        assert_eq!(lookup(&ROUTES[1..], ip("203.0.113.9")), None);
        assert_eq!(lookup(&ROUTES[1..], ip("10.0.3.40")), Some(1));
        // The order of the lines does not matter.
        let mut backwards = ROUTES;
        backwards.reverse();
        for destination in ["10.0.3.40", "10.0.7.9", "192.168.50.20", "203.0.113.9"] {
            let there = lookup(&backwards, ip(destination)).map(|at| backwards[at].key);
            assert_eq!(there, key(destination), "{destination}");
        }
        // Each gateway is a neighbour on an attached network, and each
        // source address is the node's own on that network.
        for route in ROUTES {
            if let Some(gateway) = route.via {
                let through = &ROUTES[lookup(&ROUTES[1..], gateway).expect("a route") + 1];
                assert!(through.via.is_none() && through.dev == route.dev);
            } else {
                assert!(route.holds(route.src));
            }
        }
        // The table is the one the lesson prints.
        let text = words(&lesson());
        for route in ROUTES {
            assert!(
                text.contains(&format!("\n{}", route.head())),
                "{}",
                route.head()
            );
        }
        assert!(text.contains("10.0.7.9 via 10.0.3.254 dev eth0 src 10.0.3.17 uid 1000"));
    }

    #[test]
    fn the_route_figure_follows_its_controls() {
        let mut f = Routing::new(&fig("net-route"));
        assert_eq!(f.size(), (400, 300));
        assert!(f.reached("route=lan&via=link&dev=eth0&matches=3&dest=10.0.3.40&first=10"));
        assert_eq!(
            f.readout(),
            "A packet to 10.0.3.40 matches 3 of the 4 routes and the longest is 10.0.3.0/24, so it goes straight to its neighbour 10.0.3.40 on eth0, with source address 10.0.3.17."
        );
        let drawn = f.draw();
        for part in [
            "a packet to 10.0.3.40",
            "default via 10.0.3.1 dev eth0",
            "10.0.0.0/16 via 10.0.3.254 dev eth0",
            "10.0.3.0/24 dev eth0 scope link",
            "192.168.50.0/24 dev eth1 scope link",
            "10.0.3.40 cut to 16 bits is 10.0.0.0: match",
            "10.0.3.40 cut to 24 bits is 10.0.3.0: match",
            "10.0.3.40 cut to 24 bits is 10.0.3.0, not 192.168.50.0",
            "straight to 10.0.3.40, a neighbour on eth0",
            "dev eth0 src 10.0.3.17",
        ] {
            assert!(drawn.contains(part), "{part}");
        }
        assert_eq!(drawn.matches("longest match: wins").count(), 1);
        assert_eq!(drawn.matches("matches, but shorter").count(), 2);
        assert_eq!(drawn.matches("no match").count(), 1);

        f.act(&set("third", 7.0));
        assert!(f.reached("route=site&via=10.0.3.254&matches=2&dest=10.0.7.40"));
        assert!(f.draw().contains("to the gateway 10.0.3.254, out of eth0"));
        assert!(f.draw().contains("via 10.0.3.254 dev eth0 src 10.0.3.17"));
        assert!(
            f.draw()
                .contains("frame to the MAC of 10.0.3.254 · from 10.0.3.17")
        );

        f.act(&set("second", 1.0));
        assert!(f.reached("route=default&via=10.0.3.1&matches=1&first=10"));
        assert!(f.readout().contains("matches only the default route"));

        f.act(&choose("dest", 1));
        assert!(f.reached("route=storage&via=link&dev=eth1&dest=192.168.50.20"));
        assert!(f.readout().ends_with("with source address 192.168.50.17."));
        assert!(
            f.draw()
                .contains("frame to the MAC of 192.168.50.20 · from 192.168.50.17")
        );
        f.act(&set("third", 51.0));
        assert!(f.reached("route=default&dev=eth0"));
        f.act(&choose("dest", 2));
        assert!(f.reached("route=default&dest=203.0.113.9&first=203"));
        f.act(&set("second", 999.0));
        assert!(f.reached("dest=203.255.113.9"));

        let started = Routing::new(&fig("net-route").set("dest", "10.0.7.9"));
        assert!(started.reached("route=site"));
        assert!(
            started
                .controls()
                .iter()
                .any(|c| matches!(c, Control::Pick { chosen, .. } if *chosen == usize::MAX))
        );
    }

    #[test]
    fn a_bind_address_decides_who_connects() {
        use Outcome::{Connected, Refused, Timeout};
        let open = |bound: Option<u32>| {
            [LOOPBACK, LAN, OVERLAY].map(|destination| attempt(bound, false, destination))
        };
        assert_eq!(open(None), [Refused, Refused, Refused]);
        assert_eq!(open(Some(LOOPBACK)), [Connected, Refused, Refused]);
        assert_eq!(open(Some(ANY)), [Connected, Connected, Connected]);
        assert_eq!(open(Some(LAN)), [Refused, Connected, Refused]);
        assert_eq!(open(Some(OVERLAY)), [Refused, Refused, Connected]);
        // A dropped packet is never answered, whatever listens.
        for (_, bound) in BINDS {
            assert_eq!(attempt(bound, true, LAN), Timeout);
        }
    }

    #[test]
    fn the_bind_figure_tries_connections() {
        let mut f = Bind::new(&fig("net-bind"));
        assert_eq!(f.size(), (400, 312));
        assert!(f.reached("bind=loopback&firewall=0&self=untried&lan=untried&overlay=untried"));
        assert!(f.readout().ends_with("No client has tried yet."));
        let drawn = f.draw();
        for part in [
            "data-hit=\"client:self\"",
            "data-hit=\"client:lan\"",
            "data-hit=\"client:overlay\"",
            "→ 192.168.1.20:8000",
            "→ 100.101.7.42:8000",
            "tailscale0",
            "LISTEN 0   5   127.0.0.1:8000   0.0.0.0:*",
            "users:((&quot;python3&quot;,pid=4242,fd=3))",
        ] {
            assert!(drawn.contains(part), "{part}");
        }
        assert_eq!(drawn.matches(">listening<").count(), 1);
        assert_eq!(drawn.matches(">not listening<").count(), 2);

        for client in ["client:self", "client:lan", "client:overlay"] {
            f.act(&hit(client));
        }
        assert!(f.reached("self=ok&lan=refused&overlay=refused&lan=no"));
        assert!(!f.reached("lan=timeout"));
        assert!(
            f.readout()
                .contains("The overlay peer dialled 100.101.7.42:8000 and was refused")
        );
        assert!(f.draw().contains(">connected<") && f.draw().contains(">refused<"));

        // A change is a new situation: the attempts are forgotten.
        f.act(&choose("bind", 2));
        assert!(f.reached("bind=any&self=untried&lan=untried"));
        f.act(&press("firewall"));
        for client in ["client:self", "client:lan", "client:overlay"] {
            f.act(&hit(client));
        }
        assert!(f.reached("firewall=1&self=ok&lan=timeout&lan=no&overlay=ok"));
        assert!(f.draw().contains(">timeout<") && f.draw().contains(">firewall<"));
        assert!(
            f.readout()
                .contains("The firewall drops packets for port 8000")
        );
        f.act(&hit("client:lan"));
        assert!(
            f.readout()
                .contains("The LAN neighbour dialled 192.168.1.20:8000 and timed out")
        );
        assert_eq!(f.draw().matches(">listening<").count(), 3);

        f.act(&press("firewall"));
        f.act(&choose("bind", 0));
        assert!(f.draw().contains("no line for port 8000: nothing listens"));
        assert!(f.draw().contains(">stopped<"));
        f.act(&hit("client:self"));
        assert!(f.reached("bind=stopped&self=refused"));
        assert!(f.readout().starts_with("The service is stopped"));
        f.act(&hit("client:nobody"));
        assert!(f.reached("self=refused&lan=untried"));

        let started = Bind::new(
            &fig("net-bind")
                .set("bind", "lan")
                .set("port", 8080)
                .set("firewall", 1),
        );
        assert!(started.reached("bind=lan&firewall=1"));
        assert!(started.draw().contains("192.168.1.20:8080"));
        assert!(
            started
                .readout()
                .contains("fits only connections made to 192.168.1.20.")
        );
    }

    #[test]
    fn a_transfer_takes_its_bits_over_the_rate() {
        // The lesson's 1 TB.
        assert_eq!(transfer_seconds(1_000, 1_000, 100), 8_000.0);
        assert_eq!(transfer_seconds(1_000, 10_000, 100), 800.0);
        assert_eq!(transfer_seconds(1_000, 100_000, 100), 80.0);
        assert_eq!(span(8_000.0), "2 h 13 min");
        assert_eq!(span(800.0), "13 min 20 s");
        assert_eq!(span(80.0), "80 s");
        // Bits against bytes.
        assert_eq!(rate_text(1e9 / 8.0), "125 MB/s");
        assert_eq!(rate_text(10e9 / 8.0), "1.25 GB/s");
        assert_eq!(rate_text(100e9 / 8.0), "12.5 GB/s");
        assert_eq!(rate_text(5e6 / 8.0), "625 kB/s");
        // The goal's 10 TB in an hour: 22.2 Gbit/s.
        let needed: f64 = 10e12 * 8.0 / 3_600.0 / 1e9;
        assert!((needed - 22.2).abs() < 0.05);
        assert_eq!(transfer_seconds(10_000, 10_000, 80), 10_000.0);
        assert_eq!(transfer_seconds(10_000, 10_000, 100), 8_000.0);
        assert!(transfer_seconds(10_000, 25_000, 90) < 3_600.0);
        assert!(transfer_seconds(10_000, 25_000, 85) > 3_600.0);
        assert_eq!((100.0 * needed / 40.0).ceil(), 56.0);
        assert_eq!((100.0 * needed / 100.0).ceil(), 23.0);
        // Times as people say them.
        assert_eq!(span(0.02), "0.02 s");
        assert_eq!(span(8.9), "8.9 s");
        assert_eq!(span(120.0), "2 min");
        assert_eq!(span(10_000.0), "2 h 46 min");
        assert_eq!(span(7_200.0), "2 h");
        assert_eq!(span(3.0 * 86_400.0), "3 days");
        assert_eq!(span(800_000.0), "9 days 6 h");
        assert_eq!(span(100.0 * 86_400.0), "100 days");
        assert_eq!(span(1.6e9), "50.7 years");
        assert_eq!(size_text(500), "500 GB");
        assert_eq!(size_text(10_000), "10 TB");
        assert_eq!(size_text(1_000_000), "1 PB");
        assert_eq!(speed_text(100), "100 Mbit/s");
        assert_eq!(speed_text(2_500), "2.5 Gbit/s");
    }

    #[test]
    fn the_transfer_figure_follows_its_sliders() {
        let mut f = Transfer::new(&fig("net-transfer"));
        assert_eq!(f.size(), (400, 244));
        assert!(f.reached("gb=1000&mbit=1000&percent=100&over=7999&under=8001"));
        assert_eq!(
            f.readout(),
            "1 TB over 1 Gbit/s at 100% moves 125 MB/s and takes 8\u{202f}000 s = 2 h 13 min. At the full rate of a link, the same data takes 2 h 13 min at 1 Gbit/s, 13 min 20 s at 10 Gbit/s and 80 s at 100 Gbit/s."
        );
        let drawn = f.draw();
        for part in [
            "1 TB = 8\u{202f}000 Gbit to move",
            "1 Gbit/s × 100% = 1 Gbit/s = 125 MB/s",
            "8\u{202f}000 s = 2 h 13 min",
            "this link",
            ">13 min 20 s<",
            ">80 s<",
            "30 days",
        ] {
            assert!(drawn.contains(part), "{part}");
        }
        f.act(&set("size", 12.0));
        f.act(&set("speed", 3.0));
        f.act(&set("share", 80.0));
        assert!(f.reached("gb=10000&mbit=10000&percent=80&over=3600"));
        assert!(f.draw().contains("10 Gbit/s × 80% = 8 Gbit/s = 1 GB/s"));
        f.act(&set("speed", 4.0));
        assert!(f.reached("mbit=25000&over=3600"));
        f.act(&set("share", 90.0));
        assert!(f.reached("gb=10000&under=3600"));
        // The ends of the sliders.
        f.act(&set("size", 0.0));
        f.act(&set("speed", 99.0));
        f.act(&set("share", 100.0));
        assert!(f.reached("gb=1&mbit=400000") && f.draw().contains(">0.02 s<"));
        f.act(&set("size", 18.0));
        f.act(&set("speed", 0.0));
        f.act(&set("share", 0.0));
        assert!(f.reached("gb=1000000&mbit=100&percent=5"));
        assert!(f.draw().contains("0.005 Gbit/s = 625 kB/s"));
        assert!(f.draw().contains("years"), "{}", f.readout());
        // A parameter between two stops takes the nearest.
        let near = Transfer::new(&fig("net-transfer").set("gb", 9_000).set("mbit", 30_000));
        assert!(near.reached("gb=10000&mbit=25000"));
    }

    #[test]
    fn every_goal_of_the_lesson_can_be_reached() {
        let lesson = lesson();
        let goals: Vec<&str> = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .filter_map(|q| q.id.rsplit('.').next())
            .collect();
        assert_eq!(goals, ["sixtytwo", "shared", "second", "overlay", "hour"]);

        let (mut sixtytwo, want) = goal(&lesson, "sixtytwo");
        assert!(!sixtytwo.reached(&want));
        sixtytwo.act(&set("prefix", 25.0));
        assert!(!sixtytwo.reached(&want));
        sixtytwo.act(&set("prefix", 26.0));
        assert!(sixtytwo.reached(&want), "{}", sixtytwo.readout());

        let (mut shared, want) = goal(&lesson, "shared");
        assert!(!shared.reached(&want));
        for prefix in [21.0, 19.0] {
            shared.act(&set("prefix", prefix));
            assert!(!shared.reached(&want), "{}", shared.readout());
        }
        shared.act(&set("prefix", 20.0));
        assert!(shared.reached(&want), "{}", shared.readout());
        // Another pair's longest prefix is not this goal.
        shared.act(&choose("second", 0));
        shared.act(&set("prefix", 24.0));
        assert!(shared.reached("longest=1") && !shared.reached(&want));

        let (mut second, want) = goal(&lesson, "second");
        assert!(!second.reached(&want));
        second.act(&set("third", 7.0));
        assert!(second.reached(&want), "{}", second.readout());
        second.act(&set("second", 1.0));
        assert!(!second.reached(&want));

        // Only the overlay address keeps both others out.
        let (mut overlay, want) = goal(&lesson, "overlay");
        let try_all = |f: &mut dyn Figure| {
            for client in ["client:self", "client:lan", "client:overlay"] {
                f.act(&hit(client));
            }
        };
        for (bind, firewall) in (0..BINDS.len()).flat_map(|b| [(b, false), (b, true)]) {
            overlay.act(&choose("bind", bind));
            if overlay.reached("firewall=1") != firewall {
                overlay.act(&press("firewall"));
            }
            assert!(!overlay.reached(&want), "before a client has tried");
            try_all(overlay.as_mut());
            assert_eq!(
                overlay.reached(&want),
                BINDS[bind].0 == "overlay",
                "{}",
                overlay.readout()
            );
        }
        // And the machine alone: only loopback.
        overlay.act(&press("firewall"));
        overlay.act(&choose("bind", 1));
        try_all(overlay.as_mut());
        assert!(overlay.reached("self=ok&lan=no&overlay=no"));

        let (mut hour, want) = goal(&lesson, "hour");
        assert!(!hour.reached(&want));
        hour.act(&set("share", 100.0));
        assert!(!hour.reached(&want), "{}", hour.readout());
        hour.act(&set("speed", 5.0));
        hour.act(&set("share", 55.0));
        assert!(!hour.reached(&want), "{}", hour.readout());
        hour.act(&set("share", 60.0));
        assert!(hour.reached(&want), "{}", hour.readout());
        hour.act(&set("speed", 6.0));
        hour.act(&set("share", 25.0));
        assert!(hour.reached(&want), "{}", hour.readout());
        hour.act(&set("share", 20.0));
        assert!(!hour.reached(&want));
        // A smaller dataset is not the answer.
        hour.act(&set("size", 0.0));
        assert!(!hour.reached(&want));
    }

    #[test]
    fn the_lesson_keeps_the_rules_and_its_numbers() {
        let lesson = lesson();
        assert_eq!(lesson.id, "linux.network");
        assert!(
            (18..=24).contains(&lesson.steps.len()),
            "{}",
            lesson.steps.len()
        );
        let questions = lesson.questions().count();
        assert!((8..=10).contains(&questions), "{questions}");
        let calculations = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert!(calculations >= 3);
        assert!(matches!(lesson.steps.first(), Some(Step::Text { .. })));
        assert!(
            matches!(lesson.steps.last(), Some(Step::Text { body }) if body.starts_with("**What you can do now**"))
        );
        // Never more than two texts running, and a figure is followed by
        // a question.
        for run in lesson.steps.windows(3) {
            assert!(!run.iter().all(|s| matches!(s, Step::Text { .. })));
        }
        for pair in lesson.steps.windows(2) {
            if matches!(pair[0], Step::Figure { .. }) {
                assert!(matches!(pair[1], Step::Question(_)));
            }
        }
        let mut figures = std::collections::BTreeSet::new();
        for step in &lesson.steps {
            let spec = match step {
                Step::Figure { figure, .. } => Some(figure),
                Step::Question(q) => q.figure.as_ref(),
                _ => None,
            };
            if let Some(spec) = spec {
                assert!(spec.id.starts_with("net-"), "{}", spec.id);
                let drawn = figure(spec).expect("the figure exists");
                let (width, height) = drawn.size();
                assert!(width <= 400 && height <= 340, "{}", spec.id);
                assert!(drawn.readout().ends_with('.'), "{}", spec.id);
                assert!(drawn.controls().len() <= 4, "{}", spec.id);
                figures.insert(spec.id.clone());
            }
        }
        assert_eq!(figures.len(), 4);
        assert!(figure(&fig("net-nothing")).is_none());
        let text = words(&lesson);
        assert!(!text.contains('—'), "an em dash");
        // No combining marks: the fonts draw them beside the letter.
        assert!(!text.chars().any(|c| ('\u{300}'..='\u{36f}').contains(&c)));

        // The numbers asked for, worked out here.
        assert_eq!(asked(&lesson, "hosts22"), usable_hosts(22) as f64);
        let ephemeral = 60_999 - 32_768 + 1;
        assert_eq!(asked(&lesson, "ports"), f64::from(ephemeral));
        assert_eq!(ephemeral, 28_232);
        assert_eq!(65_535 - 1_024 + 1, 64_512);
        let (requests, round_trip_ms) = (1_000.0, 20.0);
        assert_eq!(asked(&lesson, "trips"), requests * round_trip_ms / 1e3);
        assert!((requests * 0.2 / 1e3 - 0.2_f64).abs() < 1e-12);
        // A fresh connection for each: the handshake, TLS, the request.
        assert_eq!(requests * round_trip_ms * 3.0 / 1e3, 60.0);

        // And the ones the text states. Six retries of the SYN, the wait
        // doubling from one second: given up after 127 s.
        let waits: Vec<u32> = (0..=6).map(|retry| 1 << retry).collect();
        assert_eq!(waits.iter().sum::<u32>(), 127);
        // The payload of a full TCP packet against what Ethernet sends
        // for it: preamble 8, header 14, checksum 4, gap 12.
        let payload = 1_500.0 - 20.0 - 20.0;
        let on_the_wire = 1_500.0 + 8.0 + 14.0 + 4.0 + 12.0;
        let overhead: f64 = 100.0 * (1.0 - payload / on_the_wire);
        assert!((overhead - 5.0).abs() < 0.2, "{overhead}");
        // Light in fibre: 200 km a millisecond, there and back.
        assert_eq!(2.0 * 1_000.0 / 200.0, 10.0);
        assert_eq!(9_000 / 1_500, 6);
        assert_eq!(1_u32 << 16, 65_536);
    }
}
