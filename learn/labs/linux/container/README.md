# The container lab

The material of the second lab of the course "Fluent Linux": a small web
server to run as a service of your own, a script for a timer, and two
programs to put inside a cgroup's limits.

The lab lesson in Learn ("A service, a network and a container by hand")
says what to predict before each step and what to look for after it. It is
done on a Linux machine with systemd, reached over ssh. macOS has neither
systemd nor cgroups, so there only `hello` is of use.

## Setting up

It needs Rust 1.85 or newer (`cargo`) and `curl`, and nothing else: there
are no dependencies. Copy the folder out of the repository, so the work is
your own. The unit files expect it at `~/container-lab`:

```bash
cp -r learn/labs/linux/container ~/container-lab
```

```bash
cd ~/container-lab
```

```bash
cargo build --release
```

If `cargo` answers that it could not choose a version, the machine has a
toolchain for the repository only and no default one. `rustup default
stable` sets one.

## What is in the folder

Read each file before you run it; each is short and commented.

| File | What it is |
| --- | --- |
| `src/bin/hello.rs` | A web server on the one address it is given: `hello 127.0.0.1:28080`. `/` greets with its process id, `/bytes/64` sends 64 MiB of zeros, `/crash` exits with status 1, `/quit` with status 0. It logs to standard error. |
| `src/bin/hog.rs` | Takes memory 8 MiB at a time and uses it, printing as it goes, and stops by itself at 200 MiB. |
| `src/bin/spin.rs` | Keeps one core busy for a number of seconds (`spin 10`), then prints the time by the clock and the time it was on a processor. |
| `tick.sh` | Asks the web server for its greeting once. Exit status 0 when it answered, 1 when not. It takes the port as its argument, 28080 without one. |
| `units/learn-lab-web.service` | The user unit the lab has you write for `hello`, to compare yours with. |
| `units/learn-lab-twin.service` | A second unit on the same port, which cannot start: for meeting the start limit. |
| `units/learn-lab-tick.service`, `units/learn-lab-tick.timer` | A timer that runs `tick.sh` every minute. |

The units go into `~/.config/systemd/user/`. They listen on 127.0.0.1 and
port 28080 only. If that port is taken on your machine (`ss -tln` shows
it), change it in the `ExecStart=` lines, and give the same port to
`tick.sh`.

## Limits that keep the machine safe

- `hog` stops by itself at 200 MiB. The lab runs it inside
  `systemd-run --user --scope -p MemoryMax=64M -p MemorySwapMax=0`, where
  the kernel kills it at 64 MiB and touches nothing else.
- `spin` stops by itself after the seconds it was given.
- `hello` sends at most 1024 MiB for one request and holds none of it in
  memory.

## Cleaning up

The last step of the lab removes the units. In short:

```bash
systemctl --user disable --now learn-lab-tick.timer learn-lab-web.service
```

```bash
rm ~/.config/systemd/user/learn-lab-*
```

```bash
systemctl --user daemon-reload
```

```bash
systemctl --user list-units 'learn-lab-*' --all
```

The last command must list no units.
