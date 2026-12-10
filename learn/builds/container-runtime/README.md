# container-runtime

The build of the course *Fluent Linux*: a container runtime, written in
Rust from the system calls up. It runs a command the way Docker's `runc`
runs it: in its own PID, mount, UTS, IPC and network namespaces, on a
root filesystem of its own, inside a cgroup that limits it, with an init
that collects its children.

When it is finished you will have built every part of "a container" by
hand, and the word will have stopped being magic: a container is a
process that the kernel shows less of the machine to. The command is
called `box`:

```bash
sudo ./target/debug/box run --rootfs rootfs --memory 64M --cpus 0.5 -- /bin/sh
```

The shell it starts is PID 1, sees only its own processes, has its own
hostname and no network, and is killed with status 137 when it uses more
memory than you allowed.

This folder is the starter. `src/` holds the whole public interface with
its documentation, and every body that is yours to write is a `todo!`.
Given complete are `src/main.rs`, which only calls the library, the two
measuring programs in `src/bin`, and the example `startup`. The tests in
`tests/` are the specification. There is one dependency, `libc`, for the system
calls Rust's standard library does not offer (`unshare`, `mount`,
`pivot_root`, `sethostname`, `prctl`, `sigwait` and their neighbours).

## Start

1. Copy this folder into a new repository of your own, on a Linux
   machine. The finished build is yours and goes into your portfolio, so
   it should live in your history from the first commit.

   ```bash
   cp -r learn/builds/container-runtime ~/code/container-runtime
   cd ~/code/container-runtime
   git init
   git add .
   git commit -m "The starter"
   ```

2. Run the first milestone's tests. They all fail, each at the `todo!`
   of a function you have yet to write.

   ```bash
   cargo test --test m1_spec
   ```

3. Open `src/spec.rs` and `tests/m1_spec.rs` side by side, and make the
   tests pass one at a time.

## The rules

- **Write it yourself.** No copying from another runtime, and no asking
  an assistant to write the code. Ask it to explain an error message, a
  manual page or a piece of Rust, the way you would ask a colleague. The
  point is what you can do afterwards, and a build you did not write is
  worth nothing in a portfolio.
- **The tests are the specification.** Do not change them. When a test
  and your reading of a manual page disagree, read the page again, then
  the test's comment. There is one exception, and the section "What has
  not been run" below names it.
- **In order.** Each milestone stands on the ones before it.
- **Do not open `.reference`.** The course's repository has a reference
  solution beside this folder. It exists to prove that the tests can
  pass. Reading it before you finish takes away the reason to do this.
- **Measure, and write the numbers down** in the app as you go, not only
  at the end. Predict each number before you measure it.

## What to read

The interface you are filling in is documented in `src/`. To read it as
pages:

```bash
cargo doc --open
```

The rest is in the manual pages, and looking things up in them is part
of the build. The ones you will keep open: `namespaces(7)`,
`pid_namespaces(7)`, `mount_namespaces(7)`, `user_namespaces(7)`,
`cgroups(7)`, `unshare(2)`, `mount(2)`, `pivot_root(2)`, `signal(7)`,
`sigwait(3)`, `wait(2)` and `prctl(2)`. For cgroups the kernel's own
page *Control Group v2* is the reference, and for layers the OCI image
specification's page *Image Layer Filesystem Changeset*.

## Two layers

The crate is split in two, and the line is strict.

Everything that can be worked out without the kernel is a **pure**
function: text and values in, text and values out. The command line, the
text of every cgroup file, the tar format, the whiteouts, the list of
mounts with every flag, the decoding of a wait status. These are tested
completely, on any Linux machine, by an ordinary user.

What needs the **kernel** is small and sits on top: writing the cgroup
files, waiting for signals and children, `unshare`, the mounts,
`pivot_root`. It is tested through the `box` executable, because a
runtime forks, and a process may only fork safely while it has one
thread. A test that needs a privilege the machine does not give prints
one line saying what it skipped and why, and passes.

`unsafe` is denied in the whole crate except `src/sys.rs`, where each
system call gets one thin wrapper. That file's documentation states the
rule the wrappers keep. Every `unsafe` block gets a comment that says
why it is sound.

## The milestones

Each has one module and one test file. A milestone is done when its
command passes, and all the earlier ones still do.

**1. The command line.** `cargo test --test m1_spec`

Build `spec`: sizes such as `256M`, core counts such as `0.5`, binds,
and `parse_args`, which turns the arguments into a `Spec` or a usage
error. Then `main_with` in `src/lib.rs`, so that `box help` answers.
Afterwards you know what a command gets from the shell (lesson 1), what
`--` is for, and why 2, 125, 126 and 127 are the exit statuses they are.
In Rust: enums that carry data, exhaustive `match`, checked arithmetic.

**2. A cgroup.** `cargo test --test m2_cgroup`

Build `cgroup`: the text of `memory.max`, `cpu.max` and `pids.max`, the
counters of `memory.events`, and a `Cgroup` that is made, limited,
filled, killed and removed with file operations alone. Afterwards you
know that a cgroup is a directory (lesson 8), how a parent hands
controllers down, and why a memory limit needs a swap limit beside it
(lesson 5). Three tests use a real cgroup; the section "Where the
milestones run" says how.

**3. A tar archive.** `cargo test --test m3_tar`

Build `tar`: read and write the ustar format, header by header.
Afterwards you know what an archive is, byte for byte, and that a file's
name, mode, owner and links are just fields beside its data (lesson 2).
The last tests check your archives against the machine's `tar`, both
ways.

**4. Layers.** `cargo test --test m4_layers`

Build `layer`: unpack a stack of archives into a directory, with
whiteouts taking away what lower layers put there. Afterwards you know
what an image is, and how an archive attacks the program that unpacks
it: absolute paths, `..`, and members written through a symbolic link.
Hard links and symbolic links from lesson 2 are the whole difficulty.

**5. The plan of mounts.** `cargo test --test m5_mounts`

Build `mounts`: from a `Spec`, the exact list of `mount(2)` calls that
make a root filesystem, with every flag and option, and the options of
an overlay. Nothing is mounted yet, so this runs anywhere. Afterwards
you know why the first mount makes everything private, why a root
filesystem is bound onto itself, what a container's `/proc` and `/dev`
are made of (lessons 8 and 10), and why a read-only bind takes two
calls.

**6. An init.** `cargo test --test m6_init`

Build `init`, and the wrappers in `sys` it needs: fork, the signal mask,
`sigwait`, `waitpid`. `box init -- COMMAND` then collects orphans,
passes signals on, and exits as its command did. It is tested without a
namespace, through `prctl(PR_SET_CHILD_SUBREAPER)`. Afterwards you know
what a zombie is and who collects it, why `SIGTERM` does nothing to a
careless PID 1, and what `fork`, `exec` and `wait` each do (lessons 3
and 4). This is the first `unsafe` you write.

**7. Namespaces.** `cargo test --test m7_namespaces` (needs root)

Build `container::run` for a container without a root filesystem:
`unshare`, the ID maps of a user namespace, the fork that makes PID 1,
the pipe that holds the child back, a `/proc` of its own, the hostname.
Afterwards you know what each of the six namespaces hides (lesson 8),
why an empty network namespace has only a dead loopback (lesson 9), and
which process has to make which namespace.

**8. The root filesystem, and the whole run.** `cargo test --test m8_run` (needs root)

Carry out the plan of milestone 5, enter the new root with
`pivot_root`, and put the container in the cgroup of milestone 2 before
it runs anything. Afterwards the demonstration at the top works, and you
can say what Docker does when it starts a container, call by call.

Run everything at any time with `cargo test`. Before you commit:

```bash
cargo fmt
cargo clippy --all-targets -- -D warnings
```

Near the top of `src/lib.rs`, `#![allow(unused_variables)]` is there
because the parameters of a `todo!()` body are unused. Delete it when
the last `todo!` is gone.

## Where the milestones run

**Milestones 1 to 6 run on any Linux machine, as an ordinary user.** The
server you reach over ssh is fine.

macOS cannot run this build. Namespaces, cgroups and `pivot_root` are
Linux system calls, and the Mac's kernel has none of them.

**The three real-cgroup tests of milestone 2** need a cgroup you may
write to. Your user's systemd gives you one for the length of a command:

```bash
systemd-run --user --scope -p Delegate=yes cargo test --test m2_cgroup
```

`--scope` runs the command in a new cgroup of its own, and
`Delegate=yes` tells systemd that what happens below it is yours
(lesson 7). Without it those three tests say so in one line and pass.
One of them lets `hog` run into a limit of 24 MiB, so it needs about
that much memory for a moment.

**Milestones 7 and 8 need root**, or a kernel that lets an ordinary user
make user namespaces. Without either, each of their container tests
prints

```text
skipped: needs root or unprivileged user namespaces (see README)
```

and passes. A milestone whose tests were skipped is not done.

Do not run them as root on a machine you care about. Until your runtime
is right it makes its mistakes as root: a mount made before the mounts
are private lands on the host, and a `sethostname` outside a UTS
namespace renames the host. The tests look for both and tell you how to
undo them, but the place for this is a machine you can throw away:

- **A Linux virtual machine on your Mac.** Lima, Multipass and UTM are
  three free ways to run one on Apple silicon. Any current Ubuntu,
  Debian or Fedora has what is needed: cgroup v2, systemd, overlayfs and
  a shell. Keep the repository on the virtual machine's own disk, not in
  a folder shared with the Mac: an overlay cannot keep its upper
  directory on most shared folders.
- **A server**, if you have `sudo` on it and nothing else runs there.

The crate needs Rust 1.88 or later. The `cargo` that a distribution
packages is usually older (Ubuntu 24.04 has 1.75), so install Rust in
the virtual machine with rustup, from <https://rustup.rs>.

Cargo should keep building as you. Only the test's executable needs to
be root, and Cargo can start it through `sudo`:

```bash
cargo test --test m7_namespaces --config "target.'cfg(unix)'.runner = 'sudo --preserve-env=RUST_BACKTRACE'"
cargo test --test m8_run --config "target.'cfg(unix)'.runner = 'sudo --preserve-env=RUST_BACKTRACE'"
```

One test of milestone 8, the memory limit, needs root itself and cgroup
v2 mounted at `/sys/fs/cgroup`; it says so when it skips.

To see whether your machine lets an ordinary user make user namespaces:

```bash
unshare --user --map-root-user --mount --uts --ipc --net --pid --fork true && echo allowed
```

If it does, the tests of milestones 7 and 8 run without `sudo` and pass
`--userns` to `box`. Some distributions refuse this by default (Ubuntu
does, through AppArmor). That is a security control. Leave it on and use
root in a virtual machine.

The tests need `sh`, `kill`, `readlink`, `unshare` and, for milestone 3,
`tar` on the machine. They keep their files under `target/tmp` and
remove them. If a test finds a mount left behind in its directory it
does not remove anything, and says what to unmount first. What it
leaves then belongs to root, and `cargo clean` as you will fail: once
`findmnt -R target/tmp` shows nothing, `sudo rm -rf target/tmp`.

## What has not been run

The course was written on a machine with no root and no user namespaces.
So, plainly:

- Every test of milestones 1 to 6 has been run against the reference
  solution and passes, the three real-cgroup tests included.
- In milestones 7 and 8, the pure tests and the tests of what `box` does
  before it needs a privilege have been run. The container tests, 13 in
  `m7_namespaces` and 9 in `m8_run`, have **never been run**, and neither
  has the reference's code behind them. They were written from the
  manual pages and the kernel's rules, and checked by reading.

If one of those tests demands something the kernel does not do, the test
is wrong and you are not. This is the one place where you may change a
test: say in your write-up what you changed and what you saw. The
sequence in `src/container.rs` is in the same position. It is the best
description the author could give without running it.

## Conventions

- **The command line** is in `src/spec.rs`, with the text `box help`
  prints. Options come before `--`, the command after it.
- **Exit statuses.** `box run` and `box init` exit with the command's
  own status, or 128 plus the signal that killed it (137 for `SIGKILL`).
  A wrong command line is 2. A container that could not be set up is
  125. A command that could not be executed is 126, and one that was not
  found is 127.
- **Messages.** Everything `box` itself says goes to the standard error
  and starts with `box: `. The standard output belongs to the command.
- **The cgroup** of a container is `box-PID` in the directory
  `--cgroup-parent` names (`/sys/fs/cgroup` if none is given), where PID
  is the process number of `box`. It is made only when a limit is asked
  for, and removed when the container has ended.
- **Sizes** are bytes, or have `K`, `M` or `G` for 2¹⁰, 2²⁰ and 2³⁰.
  `--cpus 0.5` is half a core.

## Trying it by hand

From milestone 7 on, `box` runs commands. Build it as you, run it as
root:

```bash
cargo build
sudo ./target/debug/box run --hostname demo -- /bin/sh
```

That shell still sees the machine's files. For milestone 8 it needs a
root filesystem, which is a directory with a shell and what the shell
needs. Two ways to get one.

**From the machine's own programs**, with nothing to download. The
directory is almost empty, and the machine's `/usr` is shown inside it
read-only. This is what the tests of milestone 8 do.

```bash
cargo build --release
mkdir -p rootfs/usr rootfs/etc
for name in bin sbin lib lib64; do
    if [ -L /$name ]; then cp -P /$name rootfs/; fi
done
cp /etc/ld.so.cache rootfs/etc/
cp target/release/hog target/release/burn rootfs/
```

On current distributions `/bin`, `/sbin` and `/lib` are symbolic links
into `/usr`, and the loop copies the links. Where one of them is a real
directory, make an empty directory of that name in `rootfs` and give
`box` a `--bind-ro` for it as well. `hog` and `burn` are the two
measuring programs.

Then the demonstration:

```bash
sudo ./target/debug/box run --rootfs rootfs --bind-ro /usr:/usr --hostname demo --memory 64M -- /bin/sh
```

Inside, look around before you believe it: `echo $$`, `ps ax`,
`cat /proc/sys/kernel/hostname`, `cat /proc/net/dev`, `ls /`, `ls /dev`,
`touch /usr/x`. Then run `/hog` and watch the kernel stop it. From
outside:

```bash
sudo ./target/debug/box run --rootfs rootfs --bind-ro /usr:/usr --memory 64M -- /hog; echo "status $?"
```

**From a Docker image**, if Docker is on the machine. A container that
was created but never started is enough to export an image's files:

```bash
mkdir alpine
container=$(docker create alpine)
docker export "$container" | tar -x -C alpine
docker rm "$container"
sudo ./target/debug/box run --rootfs alpine -- /bin/sh
```

This one needs no bind: the image brings its own programs and
libraries. For the same reason `hog` and `burn`, which were built
against this machine's C library, do not run in it. Do the measurements
in the first root filesystem.

A command that is PID 1 and has no handler for a signal cannot be
stopped with it: Ctrl-C does nothing to `box run -- /bin/sleep 100`.
That is the kernel's rule for an init, and `--init` is the answer to it.

`box unpack DIR LAYER.tar…` unpacks archives into a directory with your
code from milestones 3 and 4. It reads plain ustar, which is what
`tar --format=ustar -cf` writes. What Docker writes may use pax extended
headers, which this reader refuses; see "Going further".

## What to measure

Record these in the app, on the build's page. For each one, write your
prediction down first and the reason for it. A number that surprised you
is the most useful thing the build produces.

Measure with release builds (`cargo build --release --all-targets`) and
the root filesystem made from the machine's own programs.

**What a container costs to start, in milliseconds.** The example
`startup` runs a command many times and prints the median:

```bash
target/release/examples/startup 200 /bin/true
sudo target/release/examples/startup 200 target/release/box run --rootfs rootfs --bind-ro /usr:/usr -- /bin/true
```

Record the median of the second line, with the first beside it in the
note. Then find out where the time goes: leave namespaces out one at a
time, add `--memory 64M`, add `--overlay`. Say which will cost the most
before you look.

**The memory at which a limit kills, in MiB.** `hog` takes memory a
mebibyte at a time and prints how far it got:

```bash
sudo target/release/box run --rootfs rootfs --bind-ro /usr:/usr --memory 64M -- /hog
```

Record the last number it printed. It will not be 64. Before you run
it, say how far below it will stop. Afterwards find out
what else a cgroup is charged for: start a shell under the same limit
and read `memory.stat` in its cgroup from a second terminal.

**The share of a core under `--cpus 0.5`, in percent.** `burn` spins for
some seconds of the clock and prints how much processor time it got:

```bash
sudo target/release/box run --rootfs rootfs --bind-ro /usr:/usr --cpus 0.5 -- /burn 10
```

Record the percentage. Then run two at once in one container, and
predict first what each will print:

```bash
sudo target/release/box run --rootfs rootfs --bind-ro /usr:/usr --cpus 0.5 -- /bin/sh -c '/burn 10 & /burn 10 & wait'
```

## Going further

None of this is tested. Each is a good paragraph in the write-up.

- **Pax headers.** Read the extended headers (`x` and `g`) so that
  `box unpack` takes the layers of a real image, with long names and
  large files.
- **Die with the runtime.** If `box` is killed with `SIGKILL`, its
  container lives on. `prctl(PR_SET_PDEATHSIG)` in the child is the
  start of the answer; `pid_namespaces(7)` says why it is not all of it.
- **Read-only binds without root.** With `--userns`, the kernel refuses
  the second mount of a read-only bind when the directory lies on a file
  system mounted `nosuid`, `nodev` or `noexec`: the call must repeat
  those flags. Read them with `statfs(2)` and repeat them.
- **Read-only all the way down.** The second mount of a read-only bind
  changes one mount. `--bind-ro /:/host` leaves `/host/boot`,
  `/host/home` and every other file system mounted below the source
  writable, as root, from inside. `mount_setattr(2)` with
  `AT_RECURSIVE` and `MOUNT_ATTR_RDONLY` covers the whole tree.
- **Signals at the edges.** Three cases the runtime gets wrong. A
  `SIGTERM` that arrives while the container is still being set up is
  lost: it waits, blocked, and when it is unblocked the kernel drops
  it, because process 1 of a namespace has no handler for it yet. At
  a terminal, Ctrl-C reaches the command directly and once more through
  the runtime, so a command that takes a second `SIGINT` as an order
  to quit at once gets one on the first press. And a `box` started with
  `SIGCHLD` ignored never sees its child end: reset it to the default
  before anything else.
- **Binds that cannot be led astray.** The kernel resolves a bind's
  target before the root is entered, so a symbolic link inside the root
  filesystem can send the mount to a directory of the host. Resolve the
  target yourself, component by component, inside the root.
- **A network.** A pair of virtual interfaces, one end in the
  container's namespace, an address on each. Lesson 9 has the commands;
  doing it from Rust means netlink.
- **A terminal of its own.** Give the container a pseudo-terminal
  (`devpts`, `/dev/pts`, `/dev/console`) so that it does not share
  yours.
- **Less power.** Drop capabilities, set `no_new_privs`, hide parts of
  `/proc`, add a seccomp filter. This is the distance between your
  runtime and one that may run somebody else's code.
- **Limits without root.** Make the cgroup under your own delegated
  scope and combine it with `--userns`: a container with limits and no
  `sudo` at all.

## Publishing

Push the repository when the eight milestones pass, and write its README
for a stranger. Replace this file: it is the course's, and the write-up
should be yours. What a reader wants to find:

- what it is, in two sentences, and how to run a command in it;
- the sequence: which process makes which namespace, in what order, and
  why that order, in your own words;
- what it isolates and what it does not. Be exact about why nobody
  should run untrusted code in it;
- one design decision you would defend and one you would change;
- your three measurements, each beside the prediction you made first,
  with the machine and kernel they were taken on;
- on which machine the tests of milestones 7 and 8 really ran, and
  anything you had to change in them;
- what you would do next.

Then enter the repository's address on the build's page in the app.
