//! The second lab: a service, a network and a container by hand.
//!
//! Its material is the folder `learn/labs/linux/container`. Every command
//! that needs no root was run on an Ubuntu server with systemd, and the
//! outputs quoted are from those runs, with the machine's names replaced.
//! The steps that need root, a second machine or a listener beyond
//! loopback could not be run there and are written from the mechanism.

use learn_types::{FigureSpec, Lesson};

use crate::kit::Figure;

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![lab()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(_spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    None
}

#[allow(clippy::too_many_lines)]
fn lab() -> Lesson {
    Lesson::new(
        "linux",
        "lab-container",
        "A service, a network and a container by hand",
        90,
    )
    .lab()
    .summary("Run a program of your own as a systemd service, find and reach its socket from the server and from your Mac, then put a process inside the limits and the namespaces a container is made of.")
    .text(
        "The lessons since the first lab were about a machine far away: ssh and tmux, systemd and its logs, namespaces and cgroups, networking, and what `/proc` and `/sys` tell you. This lab is the same ground on your own server, in three parts.

1. **A service.** A small web server becomes a unit that systemd starts, logs, restarts and gives up on.
2. **A network.** You find its socket, reach it at one address and are refused at another, and reach it from your Mac through ssh.
3. **A container by hand.** A memory limit, a CPU quota, a set of namespaces and a layered root: the parts of a container, one at a time.

Do it on the server, over ssh, with **two terminals** there: two ssh sessions, or two panes of tmux. macOS has no systemd and no cgroups, so your Mac is needed only for the tunnel in part 2.

Everything here runs as you, an ordinary user, except one task near the end, which needs root and says so. As before: **predict first**, then run, then explain what you see.",
    )
    .task(
        "**Get the lab and run the server by hand.** On the server, from the root of the repository:

```bash
cp -r learn/labs/linux/container ~/container-lab
```

```bash
cd ~/container-lab
```

```bash
cargo build --release
```

If the repository is only on your Mac, copy the folder across from there with `scp -r learn/labs/linux/container you@server:container-lab`, where `you@server` is what you give ssh to log in.

Read `src/bin/hello.rs`, `src/bin/hog.rs`, `src/bin/spin.rs` and `tick.sh`: each is short. Then see which ports are taken:

```bash
ss -tln
```

The lab uses port 28080. If a line already ends its local address in `:28080`, pick another port above 20000 and use it wherever the lab says 28080.

Now run the server as any program, in the foreground:

```bash
./target/release/hello 127.0.0.1:28080
```

It prints `listening on 127.0.0.1:28080, pid 4242`, with its own process id, and waits. In the second terminal:

```bash
curl http://127.0.0.1:28080/
```

The answer is `hello from pid 4242`, and the first terminal gains a line such as `127.0.0.1:51234 asked for /`: the address and port the request came from. Stop the server with Ctrl-C.

That is the whole program: it listens, answers, and writes one line per event to standard error. It knows nothing about services. Everything else in part 1 is systemd's doing.",
    )
    .task(
        "**Write a unit, start it, and find its output.** A user unit lives in your home directory and is run by your own systemd, the **user manager**, with your rights.

```bash
mkdir -p ~/.config/systemd/user
```

With your editor, write the file `~/.config/systemd/user/learn-lab-web.service`:

```ini
[Unit]
Description=Learn lab: a small web server

[Service]
ExecStart=%h/container-lab/target/release/hello 127.0.0.1:28080
Restart=on-failure
RestartSec=1

[Install]
WantedBy=default.target
```

`%h` stands for your home directory. `ExecStart` takes a full path and no shell: no `~`, no pipes, no `&&`. The lab's `units` folder has this file, to compare yours with.

```bash
systemctl --user daemon-reload
```

```bash
systemctl --user start learn-lab-web
```

```bash
systemctl --user status learn-lab-web
```

You should see, among other lines:

```text
● learn-lab-web.service - Learn lab: a small web server
     Loaded: loaded (/home/you/.config/systemd/user/learn-lab-web.service; disabled; preset: enabled)
     Active: active (running) since …
   Main PID: 4301 (hello)
     CGroup: /user.slice/user-1000.slice/user@1000.service/app.slice/learn-lab-web.service
             └─4301 /home/you/container-lab/target/release/hello 127.0.0.1:28080
```

and under them the newest lines of its log. If `Active` says `failed` with `status=203/EXEC`, systemd could not run the path in `ExecStart`: check it, and that you built the lab. If `systemctl --user` cannot reach the bus at all, you are not in a login session of your own (you came in through `su` or `sudo -i`): log in directly over ssh.

In the second terminal, follow the log and leave it running for the next tasks:

```bash
journalctl --user -u learn-lab-web -f
```

In the first, `curl http://127.0.0.1:28080/` twice: a line `hello[4301]: 127.0.0.1:51240 asked for /` appears for each. The program only wrote to standard error. Look at where that leads:

```bash
ls -l /proc/$(systemctl --user show -p MainPID --value learn-lab-web)/fd
```

```text
0 -> /dev/null
1 -> socket:[3096493]
2 -> socket:[3096493]
3 -> socket:[3096497]
```

Standard input is `/dev/null`. Standard output and standard error are one and the same socket, whose other end is the journal: that is how a `print` becomes a log line with a time, a unit and a process id, with no logging code in the program. Descriptor 3 is another socket: the one the server listens on.

```bash
cat /proc/$(systemctl --user show -p MainPID --value learn-lab-web)/cgroup
```

It prints one line, ending in `/app.slice/learn-lab-web.service`: the same path as `CGroup` in the status. systemd keeps every unit in a cgroup of its own. That is how it knows which processes belong to a service, however they fork, and where part 3 will set limits.",
    )
    .multi(
        "restart",
        "The unit says `Restart=on-failure`. The server has no signal handlers. After which of these does systemd start it again?",
        &[
            "You kill it with `kill -KILL`",
            "You kill it with `kill -TERM`",
            "It exits by itself with status 1",
            "It exits by itself with status 0",
            "You run `systemctl --user stop learn-lab-web`",
        ],
        &[0, 2],
        "`on-failure` means: restart when the end was not a clean one. A clean end is exit status 0, or death by one of four signals that are ordinary ways to ask a program to leave: HUP, INT, TERM and PIPE. So status 1 is a failure, and so is KILL, which nothing sends politely. The out-of-memory killer uses KILL, which is why a service killed for memory comes back under this setting.

TERM is the tempting wrong one. A process that dies of TERM ends with a signal, and a shell would report 143, which does not look like success. But systemd counts it as a clean end and leaves the unit `inactive (dead)`. A service that must come back whatever happens says `Restart=always`.

`systemctl stop` is never followed by a restart, under any setting: you asked for it to be down.",
    )
    .hint("systemd calls an end clean when the exit status is 0 or the signal is HUP, INT, TERM or PIPE.")
    .task(
        r#"**End it four ways.** Keep the log following in the second terminal and watch it after each command.

```bash
kill -KILL "$(systemctl --user show -p MainPID --value learn-lab-web)"
```

The log shows the whole cycle within about a second:

```text
learn-lab-web.service: Main process exited, code=killed, status=9/KILL
learn-lab-web.service: Failed with result 'signal'.
learn-lab-web.service: Scheduled restart job, restart counter is at 1.
Started learn-lab-web.service - Learn lab: a small web server.
hello[4388]: listening on 127.0.0.1:28080, pid 4388
```

`curl http://127.0.0.1:28080/` answers again, from a new process id. The second between the death and the new start is your `RestartSec=1`.

```bash
kill -TERM "$(systemctl --user show -p MainPID --value learn-lab-web)"
```

```bash
systemctl --user status learn-lab-web
```

Now the log adds nothing, and the status says `Active: inactive (dead)`. `curl` answers that it could not connect, with exit status 7. Start it again and let it fail by itself:

```bash
systemctl --user start learn-lab-web
```

```bash
curl http://127.0.0.1:28080/crash
```

`curl` reports an empty reply (exit status 52): the server left before answering. The log shows `crashing, as asked`, then `Main process exited, code=exited, status=1/FAILURE`, `Failed with result 'exit-code'`, and a restart. Last, a clean exit:

```bash
curl http://127.0.0.1:28080/quit
```

The log shows `leaving, as asked` and no restart. Bring the service back for the rest of the lab:

```bash
systemctl --user start learn-lab-web
```"#,
    )
    .number(
        "burst",
        "A service fails the moment it starts, every time. Its unit says `Restart=on-failure` and `RestartSec=1`, and systemd's defaults allow at most 5 starts of a unit within 10 seconds. How many times is the program started before systemd gives up?",
        5.0,
        "starts",
        "The starts come about one second apart: at 0, 1, 2, 3 and 4 seconds. The sixth would come at about 5 seconds, still inside the 10 seconds that began with the first, and five is the most allowed there. systemd refuses it, logs `Start request repeated too quickly`, and leaves the unit `failed` until someone looks. The two settings are `StartLimitBurst=5` and `StartLimitIntervalSec=10s`.

The limit is there because a restart loop is not free: each start costs a fork, an exec, log lines, and often a hammering of whatever the service depends on.

Work out the same unit with `RestartSec=3`. The starts come at 0, 3, 6 and 9 seconds: four within the 10 seconds, and the fifth begins a new count. The limit is never reached, and the service is restarted for ever. Whether a broken service ends up `failed` or loops quietly depends on that arithmetic, so when you raise `RestartSec` to be gentle, raise `StartLimitIntervalSec` with it.",
    )
    .hint("One start a second. Count the starts that fit before the sixth would fall inside the same 10 seconds.")
    .task(
        "**A twin that cannot start.** Only one socket can listen on an address and port, so a second copy of the server on 28080 fails at once. The lab has a unit for it: the same `[Service]` section under another name.

```bash
cp ~/container-lab/units/learn-lab-twin.service ~/.config/systemd/user/
```

```bash
systemctl --user daemon-reload
```

```bash
systemctl --user start learn-lab-twin
```

`start` returns at once and reports no error. For a plain service systemd calls the start done as soon as the program is running; that it exits a moment later is news for the log. Wait ten seconds, then:

```bash
systemctl --user status learn-lab-twin
```

It says `Active: failed (Result: exit-code)`, and the log under it ends:

```text
learn-lab-twin.service: Scheduled restart job, restart counter is at 5.
learn-lab-twin.service: Start request repeated too quickly.
learn-lab-twin.service: Failed with result 'exit-code'.
Failed to start learn-lab-twin.service - Learn lab: a second server on a port that is taken.
```

The reason is the program's own line. Ask for it by the program's name:

```bash
journalctl --user -t hello --since -2min
```

Five times `cannot listen on 127.0.0.1:28080: Address already in use (os error 98)`, among the lines of the first server. Asked with `-u learn-lab-twin`, the journal may show fewer of them. It labels a line with its unit by looking up the sender's cgroup, and a process that lives for a few milliseconds can be gone before the journal has looked. Remember `-t` when a short-lived service seems to have logged nothing.

```bash
systemctl --user show learn-lab-twin -p StartLimitBurst -p StartLimitIntervalUSec
```

This prints `StartLimitIntervalUSec=10s` and `StartLimitBurst=5`, the two defaults from the question. A failed unit stays listed until it is reset:

```bash
systemctl --user --failed
```

```bash
systemctl --user reset-failed learn-lab-twin
```

```bash
rm ~/.config/systemd/user/learn-lab-twin.service
```

```bash
systemctl --user daemon-reload
```

`curl http://127.0.0.1:28080/` still answers with the process id it had before: the twin's five failures never touched the first service.",
    )
    .task(
        "**A timer.** systemd's answer to cron is a pair of units: a service that does one thing and ends, and a timer that starts it. Write `~/.config/systemd/user/learn-lab-tick.service`:

```ini
[Unit]
Description=Learn lab: ask the web server whether it is there

[Service]
Type=oneshot
ExecStart=%h/container-lab/tick.sh
```

and `~/.config/systemd/user/learn-lab-tick.timer`:

```ini
[Unit]
Description=Learn lab: a tick every minute

[Timer]
OnCalendar=minutely
AccuracySec=1s

[Install]
WantedBy=timers.target
```

A timer starts the service of the same name. `AccuracySec` matters: left at its default of one minute, systemd may fire the timer anywhere in the minute after it is due, so that it can wake the machine for several timers at once.

```bash
systemctl --user daemon-reload
```

```bash
systemctl --user enable --now learn-lab-tick.timer
```

```bash
systemctl --user enable learn-lab-web
```

`--now` starts the unit; `enable` by itself only makes a link in a `.wants` folder beside your units, and says so. The link is what starts a unit whenever your user manager starts. That manager lives while you are logged in: `loginctl show-user $USER -p Linger` prints `Linger=no` on a server where it stops, with all your units, when your last session ends.

```bash
systemctl --user list-timers
```

The line for `learn-lab-tick.timer` shows under `NEXT` the next full minute, and under `ACTIVATES` the service. Wait for two minutes to pass, then:

```bash
journalctl --user -u learn-lab-tick -n 6
```

```bash
journalctl --user -t tick.sh -n 5
```

The first shows a pair `Starting …` and `Finished …` for each minute, on the minute. The second shows the script's own lines, `tick.sh[5120]: tick: hello from pid 4521` (again by name, since the script lives for milliseconds).

Now take the web server away, and wait for the next minute to pass:

```bash
systemctl --user stop learn-lab-web
```

```bash
systemctl --user --failed
```

`learn-lab-tick.service` is listed as `failed`: the script exited with status 1, and its lines in the journal are curl's complaint and `tick: no answer from http://127.0.0.1:28080/`. The timer is not disturbed. `list-timers` shows the next minute as before, and it will try again then. Bring the server back:

```bash
systemctl --user start learn-lab-web
```

After the next minute the tick succeeds and is no longer listed as failed. A check that runs every minute and whose failures show in one command is the smallest form of monitoring there is.",
    )
    .choice(
        "refused",
        "The server listens on `127.0.0.1:28080`. The machine's own address on its network is `10.0.0.5`. On the server itself you run `curl http://10.0.0.5:28080/`. What happens?",
        &[
            "It answers: the request never leaves the machine, so it is the same as 127.0.0.1",
            "It is refused at once: no socket listens on that address and port",
            "It hangs until curl gives up: a firewall drops the packets",
            "It answers, but slower: the request goes out to the network and comes back",
        ],
        1,
        "A listening socket is bound to an address and a port, and the kernel hands it only the connections made to exactly that pair. A connection to 10.0.0.5 port 28080 finds no listener, and the kernel answers the opening SYN with a reset: `Connection refused`, in well under a millisecond.

The first option has one thing right: the request does not leave the machine. The kernel knows 10.0.0.5 is its own and delivers the packet locally. But local delivery does not make it the same destination. Loopback-only is the rule for anything that has no business being reached from outside: a database, a metrics page, a notebook.

A hang is what a firewall that drops packets looks like, and the difference is worth knowing. Refused means the machine answered and nothing listens there. A timeout means nothing answered at all.

To accept on every address of the machine a server binds to `0.0.0.0`, which means \"any address of mine\".",
    )
    .task(
        r#"**Find the listener, and reach it by address and by name.** Stop the following journal with Ctrl-C; you need the second terminal.

```bash
ss -tlnp
```

Among the listening TCP sockets is yours:

```text
LISTEN 0      128        127.0.0.1:28080      0.0.0.0:*    users:(("hello",pid=4521,fd=3))
```

The local address and port, any peer, and the owner with the descriptor you saw in `/proc`. `-p` names the process only for sockets that are yours; the others need root. On macOS there is no `ss`: `lsof -nP -iTCP -sTCP:LISTEN` lists listeners.

```bash
curl -sv http://127.0.0.1:28080/
```

The lines starting `*` are curl's own account: `Trying 127.0.0.1:28080...`, then a line saying the connection is established (older versions say `Connected to`). `>` marks what it sent and `<` what came back. Now find the machine's own address:

```bash
ip -4 -brief addr
```

```text
lo               UNKNOWN        127.0.0.1/8
eth0             UP             10.0.0.5/24
```

Take the address of the interface that is `UP`, without the `/24`, and use it where the lab writes 10.0.0.5:

```bash
curl -sv http://10.0.0.5:28080/
```

```text
*   Trying 10.0.0.5:28080...
* connect to 10.0.0.5 port 28080 from 10.0.0.5 port 52020 failed: Connection refused
```

`echo $?` gives 7. Now a name in place of an address:

```bash
getent hosts localhost
```

```bash
curl -sv http://localhost:28080/
```

`getent hosts` asks for an IPv6 address first, and on Ubuntu the answer is `::1 localhost`, the IPv6 loopback. curl does not even ask: it treats the name `localhost` as both loopbacks, `::1` and 127.0.0.1, and tries `::1` first, so you can watch it fall back:

```text
*   Trying [::1]:28080...
* connect to ::1 port 28080 from ::1 port 59652 failed: Connection refused
*   Trying 127.0.0.1:28080...
```

The server listens on 127.0.0.1 and `::1` is another address. A name that resolves to several addresses is tried one after the other, which is why "it works with the address but is slow with the name" is so often a first address that does not answer. A name outside the machine goes to DNS:

```bash
getent hosts www.surf.nl
```

One or more addresses, then the name. On macOS, `dscacheutil -q host -a name www.surf.nl` does the same.

Last, change the bind address. In the second terminal, start a second copy by hand on every address, on the next port:

```bash
~/container-lab/target/release/hello 0.0.0.0:28081
```

```bash
ss -tln
```

```bash
curl http://10.0.0.5:28081/
```

`ss` now lists `0.0.0.0:28081` beside `127.0.0.1:28080`, and the request that was refused is answered. The server's own line names the peer as 10.0.0.5: a connection to an address of the machine also comes from that address. Stop this copy with Ctrl-C straight away. While it runs, anyone who can reach the machine on that port gets an answer, unless a firewall stands in between."#,
    )
    .choice(
        "forward",
        "On your Mac you run `ssh -N -L 8080:127.0.0.1:28080 you@server`. Whose `127.0.0.1` is the one in the middle?",
        &[
            "The Mac's: ssh listens there on port 28080",
            "The server's: sshd there opens a connection to 127.0.0.1 port 28080 for each one made to the Mac's port 8080",
            "Both: the two loopbacks are joined for as long as the tunnel is up",
            "Neither: ssh replaces it with the server's public address",
        ],
        1,
        "`-L 8080:127.0.0.1:28080` reads: listen on port 8080 **here**, and for every connection made to it, ask the other end to connect to `127.0.0.1:28080` **from there**. The destination is looked up and dialled by sshd on the server, so its 127.0.0.1 is the server's loopback, which is exactly the address your service listens on. The bytes travel inside the ssh connection you already trust.

So a service bound to loopback only, refused from every other machine, is reachable from your Mac and from nowhere else. The server will log the request as coming from 127.0.0.1, because the process that connected to it was sshd, on the same machine.

The Mac's part is the first number only: ssh listens on the Mac's own loopback, port 8080. This is how you open a Jupyter notebook, TensorBoard or a Ray dashboard that runs on a cluster's login node without exposing it to anyone.",
    )
    .about(
        "link",
        "A link carries 100 Mbit/s. At best, how many seconds does a file of 64 MiB take over it?",
        5.4,
        0.1,
        "s",
        "Links are sold in bits per second with decimal prefixes; files are measured in bytes with binary ones. 64 MiB is 64 × 1 048 576 = 67 108 864 bytes, which is 536 870 912 bits. At 100 000 000 bits a second that takes 5.37 seconds.

The quick form: divide Mbit/s by 8 for MB/s. 100 Mbit/s is 12.5 MB/s, a gigabit link is 125 MB/s. A 500 GB dataset over a gigabit link takes 4 000 seconds at best, more than an hour: the arithmetic to do before you decide where data should live.

A measured transfer is never faster than this, and what you measure is the slowest stretch between the two ends, in the direction the data flows.",
    )
    .hint("Bits, not bytes: 64 MiB is 64 × 1 048 576 × 8 bits, and 100 Mbit/s is 100 000 000 bits a second.")
    .task(
        "**Through a tunnel from your Mac, with a stopwatch.** First the transfer with no network at all. On the server:

```bash
curl -s -o /dev/null -w '%{size_download} bytes in %{time_total} s, %{speed_download} bytes/s\\n' http://127.0.0.1:28080/bytes/64
```

It prints something like `67108864 bytes in 0.050628 s, 1325528640 bytes/s`. Over loopback nothing is sent anywhere: the kernel copies the bytes from one process to the other, at about the speed of memory. Your figure will be your machine's own.

Now on your **Mac**, in a terminal there, with what you normally give ssh in place of `you@server`:

```bash
ssh -N -L 8080:127.0.0.1:28080 you@server
```

`-N` asks for no shell, so it prints nothing and stays in the foreground: that is the tunnel. If it answers that the address is already in use, something on your Mac has port 8080: take another. In a second terminal on the Mac:

```bash
curl http://127.0.0.1:8080/
```

`hello from pid …`, from a server that accepts connections from loopback only. Its journal on the server shows the request as coming from 127.0.0.1. If curl reports an empty reply, and ssh prints a line with `open failed: connect failed: Connection refused`, the tunnel is fine and the service behind it is down.

Then the same 64 MiB through the tunnel:

```bash
curl -s -o /dev/null -w '%{size_download} bytes in %{time_total} s, %{speed_download} bytes/s\\n' http://127.0.0.1:8080/bytes/64
```

Multiply the bytes per second by 8 and divide by 1 000 000 for Mbit/s. Set it beside what your connection at home is sold as for download, and beside the answer you gave for 100 Mbit/s. It will be at or under the slower of two things: the server's link out and your link in. The zeros are not compressed on the way, unless your ssh configuration says `Compression yes`.

Stop the tunnel with Ctrl-C. `curl http://127.0.0.1:8080/` on the Mac is refused again.",
    )
    .number(
        "oom",
        "A cgroup has `memory.max` of 64 MiB and no swap. In it run a shell and `hog`, which takes memory 8 MiB at a time, uses all of it, and prints `holding N MiB` after each step. What is N in the last line it prints?",
        56.0,
        "MiB",
        "After seven steps `hog` holds 56 MiB. The eighth would bring its blocks alone to exactly 64 MiB, but the cgroup is charged for everything its processes use: the shell, the program's own code and stack, the page tables. That is a megabyte or two, enough for the eighth block not to fit.

When the cgroup reaches `memory.max` the kernel first tries to reclaim, and with no swap and nothing cached there is nothing to take. So it runs the out-of-memory killer **inside the cgroup**: it picks the largest process there, `hog`, and sends KILL. The shell reports `Killed` and an exit status of 128 + 9 = 137. No process outside the cgroup is touched, which is the point of the limit.

Note what did not happen: no allocation failed. `hog` was not told \"no\" by `malloc`; it was killed while writing to memory it had already been given. A limit is enforced on pages touched, not on memory reserved. This is the 137 of a training job or a DataLoader worker that outgrew its container.",
    )
    .hint("The limit counts everything in the cgroup, not only the blocks hog asked for. Does an eighth block fit beside anything at all?")
    .task(
        "**A memory limit.** `systemd-run --scope` asks your user manager for a new cgroup with the properties you name, and runs a command in it. Run a shell, so that you can look around from inside:

```bash
systemd-run --user --scope --unit=learn-lab-box -p MemoryMax=64M -p MemorySwapMax=0 -p OOMPolicy=continue bash
```

It prints `Running as unit: learn-lab-box.scope` and you are in a new shell, inside the limit. Everything you start here is inside it too.

```bash
cat /proc/self/cgroup
```

The path ends in `/app.slice/learn-lab-box.scope`. That path is a directory under `/sys/fs/cgroup`, and its files are the cgroup's settings and counters:

```bash
CG=/sys/fs/cgroup$(cut -d: -f3 /proc/self/cgroup)
```

```bash
cat $CG/memory.max
```

```bash
cat $CG/memory.events
```

`memory.max` holds 67108864, which is 64 × 1 048 576: systemd's `M` is binary. `memory.events` has `oom 0` and `oom_kill 0`. Now the program, which outside a limit runs to 200 MiB and stops by itself:

```bash
~/container-lab/target/release/hog
```

```text
holding 8 MiB
…
holding 56 MiB
Killed
```

```bash
echo $?
```

It prints 137. Read the counters again before you leave, since the cgroup goes when its last process does:

```bash
cat $CG/memory.events
```

```bash
cat $CG/memory.peak
```

Now `oom 1` and `oom_kill 1`, and `max` counts the times the cgroup ran into its limit on the way. `memory.peak` is 67108864: it got to the limit exactly, and no further.

```bash
exit
```

```bash
journalctl --user -u learn-lab-box.scope -n 3
```

systemd noted it as well: `The kernel OOM killer killed some processes in this unit.` The kernel's own report is in the kernel log: `sudo dmesg`, or `journalctl -k` if you are in the group `adm`.

Two of the properties were there for the experiment. Without `MemorySwapMax=0` a machine with swap would move the pages out before killing anything. Without `OOMPolicy=continue` systemd would stop the whole scope once one process in it was killed, your shell included, and leave the unit `failed`: sensible for a service, where half a service is worse than none. If a scope is left behind that way, `systemctl --user reset-failed learn-lab-box.scope` clears it.",
    )
    .number(
        "quota",
        "A scope has `CPUQuota=50%`. In it, `spin 10` keeps a busy loop going for 10 seconds by the clock and then prints how long it was on a processor. About how many seconds is that?",
        5.0,
        "s",
        "A quota is an amount of processor time per period. `CPUQuota=50%` becomes the two numbers `50000 100000` in the cgroup's `cpu.max`: 50 000 microseconds of running in every 100 000. The loop runs for 50 ms, uses up the period's allowance, and is **throttled**: taken off the processor until the next period begins. Over 10 seconds that is 100 periods of 50 ms each, 5 seconds in all.

The loop is throttled in every one of those periods, so `nr_throttled` in `cpu.stat` will be about 100. For a batch job that only means half the speed. For a server it means a request that arrives just after the allowance ran out waits up to 50 ms for no visible reason: a latency that appears only under load and never in a profile of the code.

The quota is a share of one core. On a machine with many, `CPUQuota=200%` allows two cores' worth, which is what `--cpus 2` means to Docker and a CPU limit of 2 to Kubernetes.",
    )
    .hint("50% of one core: 50 ms of running in every 100 ms.")
    .task(
        "**A CPU quota.** In the second terminal start `top` and leave it showing. In the first:

```bash
systemd-run --user --scope --unit=learn-lab-slow -p CPUQuota=50% bash
```

```bash
CG=/sys/fs/cgroup$(cut -d: -f3 /proc/self/cgroup)
```

```bash
cat $CG/cpu.max
```

It holds `50000 100000`: the quota and the period, in microseconds.

```bash
~/container-lab/target/release/spin 10
```

While it runs, `top` shows `spin` at about 50 in the `%CPU` column, and never near 100. After ten seconds it prints:

```text
10.0 s by the clock
5.0 s on a processor
```

The second figure is the kernel's own count for the process, read from `/proc/self/schedstat`.

```bash
cat $CG/cpu.stat
```

Look for three lines:

```text
nr_periods 101
nr_throttled 100
throttled_usec 3640700
```

About a hundred periods, throttled in nearly every one. `throttled_usec` is the time it stood waiting for the next period although it wanted to run; that figure need not equal the 5 s the loop lost (here it came out lower), so trust `nr_throttled` and the clock.

```bash
exit
```

Outside the scope the same `spin 10` prints two times that agree, when a core is free for it. Quit `top` with `q`.

You now have two of the three parts of a container, and they needed no root: your user manager owns its own branch of the cgroup tree, and the kernel lets it set limits there.",
    )
    .task(
        "**The namespaces you already have.** A cgroup limits how much a process may use. A **namespace** limits what it can see. Every process is in one namespace of each kind, and `/proc` shows which:

```bash
ls -l /proc/self/ns
```

Links such as `net -> net:[4026531833]`, `pid -> pid:[4026531836]`, `mnt`, `uts`, `ipc`, `user`, `cgroup` and `time`. The number names the namespace: two processes with the same number for `net` share the same interfaces, addresses and ports.

```bash
readlink /proc/$$/ns/net
```

```bash
readlink /proc/$(systemctl --user show -p MainPID --value learn-lab-web)/ns/net
```

The same number twice. Your shell and your service are in one network namespace, which is why `curl` to 127.0.0.1 reached the service. The scopes of the last two tasks were no different: a cgroup of their own, and every namespace shared.

```bash
lsns
```

One line for each kind of namespace your processes are in, with the number of your processes in it. Without root it lists only your own.

To make a new namespace a process calls `unshare`, and the command of that name does it for you. Most kinds need root. A user namespace is the way round that on many systems: inside a new one you are root over the namespaces you make next, and over nothing else. Try it:

```bash
unshare --user --map-root-user true
```

On your Ubuntu server it is refused:

```text
unshare: write failed /proc/self/uid_map: Operation not permitted
```

```bash
sysctl kernel.apparmor_restrict_unprivileged_userns
```

This prints `= 1`. Since Ubuntu 24.04 that is the default: a program without an AppArmor profile that allows it may still make a user namespace, but has no rights inside it, so mapping yourself to root there fails. The reason is that the kernel code user namespaces open up to ordinary users has had many security bugs. It is a deliberate control: leave it as it is. On a machine without it (the setting is 0 or absent, as on Debian or Fedora), `unshare --user --map-root-user` put in front of the options of the next task does the namespace half of that task with no `sudo` at all, and rootless Podman and Docker work the same way.

On this server, then, the last task needs root.",
    )
    .multi(
        "isolated",
        "As root you start `unshare --pid --fork --mount-proc --uts --net bash`. Later you mount an overlay with a lower and an upper directory and work in the merged view. Which of these are true?",
        &[
            "Inside the new shell, `echo $$` prints 1",
            "`hostname box` inside it also renames the server",
            "`ip link` inside it lists only `lo`, and that is down",
            "Appending to a file in the merged view changes the file in the lower directory",
            "Removing a file that came from the lower directory leaves it there, and puts a marker in the upper one",
        ],
        &[0, 2, 4],
        "Each flag gives the shell a new namespace of one kind. In a new **PID** namespace the first process is number 1, and it sees only itself and its descendants. A new **UTS** namespace has its own hostname, so `hostname box` changes it for that shell and leaves the server's alone. A new **network** namespace starts with nothing but a loopback interface that is down: no addresses, no routes, and none of the host's listening sockets.

The overlay is how an image is shared. The lower directory is never written to. A file that is changed is first copied whole into the upper directory (the **copy-up**), and the change is made to the copy. A file that is removed cannot be taken out of the lower directory, so the upper one gets a **whiteout**: a marker by the same name that hides it. A hundred containers from one image share one lower directory, and each owns only its changes.

Put the three together (limits from cgroups, a view of its own from namespaces, a root of its own from an overlay) and that is a container. There is no container object in the kernel; a runtime sets up these parts and then runs your program.",
    )
    .task(
        "**With root: new namespaces and a layered root.** This task needs `sudo` on a Linux machine. If you have none on the server, read it through and do it later: the README of the course's build lists ways to get a Linux machine where you are root, such as a virtual machine on your Mac.

In the first terminal:

```bash
sudo unshare --pid --fork --mount-proc --uts --net bash
```

You get a root shell in four new namespaces: PID, UTS, network, and a mount namespace that `--mount-proc` adds, with a fresh `/proc` mounted in it so that tools read the new PID namespace.

```bash
echo $$
```

```bash
ps -e
```

The first prints 1, and `ps` lists two processes in all: `bash` as PID 1 and the `ps` itself. The hundred others of the server are not hidden by `ps`; in this `/proc` they do not exist.

```bash
hostname box
```

```bash
hostname
```

It prints `box`. In the second terminal `hostname` still gives the server's name.

```bash
ip link
```

One interface, `lo`, with `state DOWN` (a machine with tunnel modules loaded adds their fallback devices, such as `sit0`, also down).

```bash
curl http://127.0.0.1:28080/
```

It fails at once with exit status 7. Your service is still running, but it listens in the host's network namespace, and this 127.0.0.1 is another one.

Leave that shell open. In the second terminal, look at it from outside:

```bash
sudo lsns -t pid
```

At least two lines: the server's PID namespace with all its processes, and one with `bash` as its command. The `PID` column of that line is the shell's process id as the host sees it. Use it in place of 6001:

```bash
sudo nsenter -t 6001 -a
```

`nsenter` joins the namespaces of that process: you have a second shell inside the box, where `hostname` prints `box` and `ps -e` shows both shells. This is what `docker exec` does. Type `exit` in this shell and then in the first one. With the last process gone, the namespaces are gone.

Now the root filesystem, in the first terminal as yourself:

```bash
mkdir -p ~/learn-lab-overlay/lower ~/learn-lab-overlay/upper ~/learn-lab-overlay/work ~/learn-lab-overlay/merged
```

```bash
cd ~/learn-lab-overlay
```

```bash
echo \"from the image\" > lower/a.txt
```

```bash
echo \"also from the image\" > lower/b.txt
```

```bash
sudo mount -t overlay overlay -o lowerdir=$PWD/lower,upperdir=$PWD/upper,workdir=$PWD/work merged
```

`ls merged` shows `a.txt` and `b.txt`, and `ls upper` shows nothing. Change one file and remove the other, both through the merged view:

```bash
echo \"changed in the container\" >> merged/a.txt
```

```bash
rm merged/b.txt
```

```bash
cat lower/a.txt
```

```bash
ls -l upper
```

`lower/a.txt` still holds its one line. `upper` now has a full copy of `a.txt` with both lines, the copy-up, and an entry `b.txt` whose line starts with `c` and has `0, 0` where a size would be: a character device numbered 0, 0, which is how overlayfs writes a whiteout. `ls merged` shows only `a.txt`, and `ls lower` still shows both files.

Clean up, with `sudo` because the mount left a directory of root's own inside `work`:

```bash
cd
```

```bash
sudo umount ~/learn-lab-overlay/merged
```

```bash
sudo rm -rf ~/learn-lab-overlay
```",
    )
    .task(
        "**Clean up.** Leave nothing running. Stop the journal or `top` if either still runs, then:

```bash
systemctl --user disable --now learn-lab-tick.timer
```

```bash
systemctl --user disable --now learn-lab-web
```

```bash
rm ~/.config/systemd/user/learn-lab-web.service ~/.config/systemd/user/learn-lab-tick.service ~/.config/systemd/user/learn-lab-tick.timer
```

```bash
systemctl --user daemon-reload
```

```bash
systemctl --user reset-failed 'learn-lab-*'
```

`disable` removes the links that `enable` made, and has to come before the files are removed, since it reads them to know which links those are. Then check each of the three ways you have learnt to ask:

```bash
systemctl --user list-units 'learn-lab-*' --all
```

```bash
systemctl --user list-timers
```

```bash
ss -tln
```

The first says `0 loaded units listed.`, the second no longer has the tick, and the third has no line with 28080. Keep `~/container-lab` if you like: nothing in it runs by itself.",
    )
    .text(
        "**What you can do now**

- Write a user unit for a program of your own, follow its log, and say from `Restart=`, `RestartSec=` and the start limit what systemd will do when it dies.
- Run something every minute with a timer, and find its failures with one command.
- Find a listening socket with `ss`, tell refused from unreachable, and reach a loopback-only service from your Mac with `ssh -L`.
- Check a transfer against the arithmetic of the link.
- Put a process in a cgroup with a memory limit or a CPU quota, and read from `memory.events` and `cpu.stat` what the limit did to it.
- Say what each namespace hides, why new ones need root on your server, and what an overlay does on a write and on a removal.

Next: the build, a container runtime. You write the program that sets all of this up and then runs a command inside it.",
    )
}

#[cfg(test)]
mod tests {
    use learn_types::{Answer, Given, LessonKind, Step};

    use super::*;

    /// The answer to the lab's question `key`.
    fn answer(key: &str) -> Answer {
        let id = format!("linux.lab-container.{key}");
        lab()
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {id}"))
            .answer
            .clone()
    }

    /// Whether `typed` is accepted as the answer to `key`.
    fn right(key: &str, typed: &str) -> bool {
        answer(key).check(&Given::Text(typed.to_owned())) == Ok(true)
    }

    /// The bodies of the lab's tasks, in order.
    fn tasks() -> Vec<String> {
        lab()
            .steps
            .iter()
            .filter_map(|step| match step {
                Step::Do { body } => Some(body.clone()),
                _ => None,
            })
            .collect()
    }

    /// The fenced blocks of `body` written in `language`.
    fn blocks(body: &str, language: &str) -> Vec<String> {
        let open = format!("```{language}\n");
        body.split(&open)
            .skip(1)
            .filter_map(|rest| rest.split("\n```").next())
            .map(str::to_owned)
            .collect()
    }

    #[test]
    fn the_lab_is_tasks_and_questions() {
        let lab = lab();
        assert_eq!(lab.id, "linux.lab-container");
        assert_eq!(lab.kind, LessonKind::Lab);
        assert!((60..=90).contains(&lab.minutes));
        assert!((14..=22).contains(&lab.steps.len()));
        assert!((6..=9).contains(&lab.questions().count()));
        assert!(
            matches!(lab.steps.last(), Some(Step::Text { body }) if body.starts_with("**What you can do now**"))
        );
        for step in &lab.steps {
            match step {
                Step::Do { body } => {
                    assert!(body.starts_with("**"), "a task with no name");
                    assert!(body.contains("```bash\n"), "a task with nothing to run");
                    assert_eq!(body.matches("```").count() % 2, 0, "an open fence");
                }
                Step::Figure { .. } => panic!("the lab has no figures"),
                Step::Text { body } => assert!(!body.contains("```")),
                Step::Question(q) => assert!(q.figure.is_none()),
            }
        }
        assert_eq!(tasks().len(), 12);
    }

    /// One command to a block, and no command that could harm the machine.
    #[test]
    fn the_commands_are_single_and_safe() {
        for body in tasks() {
            for command in blocks(&body, "bash") {
                assert_eq!(command.lines().count(), 1, "several commands: {command}");
                assert!(!command.contains(" && ") && !command.contains("; "));
                // Every unit, scope and scratch folder is the lab's own.
                if command.starts_with("systemctl --user")
                    && !command.contains("daemon-reload")
                    && !command.contains("list-timers")
                    && !command.contains("--failed")
                {
                    assert!(command.contains("learn-lab-"), "{command}");
                }
                if command.contains("systemd-run") {
                    assert!(command.contains("--user --scope --unit=learn-lab-"));
                }
                if command.starts_with("rm ") || command.contains(" rm ") {
                    assert!(
                        command.contains("learn-lab-") || command == "rm merged/b.txt",
                        "{command}"
                    );
                }
                // Root is asked for in one task only, and that task says so.
                if command.contains("sudo") {
                    assert!(body.starts_with("**With root"), "{command}");
                }
                // Nothing listens beyond loopback except the one copy that
                // the task has stopped straight away.
                if command.contains("release/hello ") {
                    assert!(
                        command.contains("127.0.0.1:28080") || command.contains("0.0.0.0:28081"),
                        "{command}"
                    );
                }
            }
        }
        // The memory experiment runs only inside its limit, with no swap.
        let limited = tasks()
            .into_iter()
            .find(|body| body.contains("target/release/hog"))
            .expect("a task that runs hog");
        let scope = limited.find("-p MemoryMax=64M -p MemorySwapMax=0");
        let run = limited.find("~/container-lab/target/release/hog");
        assert!(scope.is_some() && scope < run);
    }

    /// The unit files a task has him write are the ones in the material.
    #[test]
    fn the_units_are_the_material_s() {
        let written: Vec<String> = tasks().iter().flat_map(|b| blocks(b, "ini")).collect();
        let material = [
            include_str!("../../../../learn/labs/linux/container/units/learn-lab-web.service"),
            include_str!("../../../../learn/labs/linux/container/units/learn-lab-tick.service"),
            include_str!("../../../../learn/labs/linux/container/units/learn-lab-tick.timer"),
        ];
        assert_eq!(written.len(), material.len());
        for (mine, theirs) in written.iter().zip(material) {
            assert_eq!(mine.trim(), theirs.trim());
        }
        // The twin is the same service under another name.
        let twin =
            include_str!("../../../../learn/labs/linux/container/units/learn-lab-twin.service");
        let service = |unit: &str| {
            let from = unit.find("[Service]").expect("a service section");
            let rest = &unit[from..];
            rest.split("\n\n").next().unwrap_or(rest).trim().to_owned()
        };
        assert_eq!(service(twin), service(material[0]));
        // Every program a task runs is in the material.
        let all = tasks().join("\n");
        for program in ["hello", "hog", "spin"] {
            assert!(all.contains(&format!("~/container-lab/target/release/{program}")));
        }
        assert!(material[1].contains("%h/container-lab/tick.sh"));
    }

    /// The numbers the questions and explanations give, worked out here.
    #[test]
    fn the_answers_follow_from_the_mechanism() {
        // The start limit: one start every `gap` seconds, at most `burst`
        // in the `window` that begins with the first of a count.
        let starts_before_giving_up = |gap: u32, burst: u32, window: u32| -> Option<u32> {
            let (mut began, mut counted, mut started) = (0, 0, 0);
            for start in 0..100 {
                let at = start * gap;
                if at >= began + window {
                    began = at;
                    counted = 0;
                }
                if counted == burst {
                    return Some(started);
                }
                counted += 1;
                started += 1;
            }
            None
        };
        let gave_up = starts_before_giving_up(1, 5, 10).expect("it gives up");
        assert!(right("burst", &gave_up.to_string()));
        assert_eq!(starts_before_giving_up(3, 5, 10), None);

        // 64 MiB over 100 Mbit/s.
        let bytes: f64 = 64.0 * 1_048_576.0;
        assert!((bytes - 67_108_864.0).abs() < f64::EPSILON);
        let seconds: f64 = bytes * 8.0 / 100_000_000.0;
        assert!((seconds - 5.37).abs() < 0.005);
        assert!(right("link", &format!("{seconds:.2}")));
        assert!(right("link", "5,4"));
        assert!(!right("link", "0.67"), "bytes taken for bits");
        assert!(!right("link", "5.12"), "64 MB taken for 64 MiB");
        // The round figures of the explanation.
        assert!((100.0_f64 / 8.0 - 12.5).abs() < f64::EPSILON);
        assert!((500e9_f64 * 8.0 / 1e9 - 4_000.0).abs() < f64::EPSILON);

        // The memory limit: blocks of 8 MiB under 64 MiB, beside an
        // overhead that is more than nothing and less than a block.
        let (limit, block) = (64 * 1_048_576_u64, 8 * 1_048_576_u64);
        assert_eq!(limit, 67_108_864);
        for overhead in [1_u64, 1_048_576, block - 1] {
            let held = (limit - overhead) / block * 8;
            assert!(right("oom", &held.to_string()), "{overhead}");
        }
        assert!(!right("oom", "64"));
        assert_eq!(128 + 9, 137);
        assert_eq!(128 + 15, 143);

        // The quota: 50 ms of every 100 ms, for 10 s.
        let (quota_us, period_us, wall_us) = (50_000_u64, 100_000_u64, 10_000_000_u64);
        let periods = wall_us / period_us;
        assert_eq!(periods, 100);
        let on_cpu = periods * quota_us / 1_000_000;
        assert!(right("quota", &on_cpu.to_string()));

        // The choices.
        assert_eq!(answer("restart").check(&Given::Multi(vec![0, 2])), Ok(true));
        assert_eq!(
            answer("restart").check(&Given::Multi(vec![0, 1, 2])),
            Ok(false)
        );
        assert_eq!(answer("refused").check(&Given::Choice(1)), Ok(true));
        assert_eq!(answer("forward").check(&Given::Choice(1)), Ok(true));
        assert_eq!(
            answer("isolated").check(&Given::Multi(vec![0, 2, 4])),
            Ok(true)
        );
    }

    /// The text rules a test can check.
    #[test]
    fn the_text_keeps_the_rules() {
        let lab = lab();
        let mut all = vec![lab.summary.clone()];
        for step in &lab.steps {
            match step {
                Step::Text { body } | Step::Do { body } => all.push(body.clone()),
                Step::Question(q) => {
                    all.extend([q.prompt.clone(), q.explain.clone(), q.hint.clone()]);
                }
                Step::Figure { .. } => {}
            }
        }
        for text in all {
            assert!(!text.contains('\u{2014}'), "an em dash: {text}");
            assert!(
                !text.chars().any(|c| ('\u{0300}'..='\u{036f}').contains(&c)),
                "a combining mark: {text}"
            );
            // Nothing of the machine the lab was checked on.
            for own in ["instance-", "/home/dev", "user-1002", "100.83."] {
                assert!(!text.contains(own), "{own} in: {text}");
            }
        }
    }
}
