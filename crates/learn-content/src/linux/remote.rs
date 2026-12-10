//! Lesson 6: ssh, tmux and working on a machine far away.
//!
//! Its figures: a key login stepped through beside the files it reads, a
//! config file resolved as ssh resolves it, a port forward routed hop by
//! hop across a cluster, and a process tree when the connection drops.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, counted, pick, toggle};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![remote()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "ssh-auth" => Box::new(AuthSim::new(spec)),
        "ssh-config" => Box::new(ConfigSim::new(spec)),
        "ssh-forward" => Box::new(ForwardSim::new(spec)),
        "ssh-tmux" => Box::new(TmuxSim::new(spec)),
        _ => return None,
    })
}

// The sums of the lesson, so that a test can check its answers.

/// Seconds to send `bytes` over a line of `bits_per_second`.
fn transfer_seconds(bytes: f64, bits_per_second: f64) -> f64 {
    bytes * 8.0 / bits_per_second
}

/// The dataset of the upload question, in bytes: 50 GB.
const DATASET: f64 = 50e9;
/// A home uplink, in bits per second.
const UPLINK: f64 = 100e6;
/// The many small files: how many, and the round trip to the cluster in
/// seconds.
const SMALL_FILES: f64 = 300_000.0;
const ROUND_TRIP: f64 = 0.010;

fn remote() -> Lesson {
    let upload_minutes = transfer_seconds(DATASET, UPLINK) / 60.0;
    let waiting_minutes = SMALL_FILES * ROUND_TRIP / 60.0;
    Lesson::new("linux", "remote", "Working on a machine far away", 16)
        .summary("Set up key access to a cluster through its login node, reach a notebook on a compute node through a forwarded port, copy data the sensible way, and keep work alive when the connection drops.")
        .text(
            "The machines that matter to you now are ones you will never touch: your ARM server, a GPU box in a data centre, a cluster of a thousand nodes. Everything you do on them goes through one program, **ssh** (secure shell). It is worth taking apart, because most lost afternoons on a cluster are ssh problems: a login that fails, a notebook you cannot reach, a job that died with the Wi-Fi.

`ssh server` does four things, in this order:

1. It opens a **TCP connection** to port 22 of the server, where a program called `sshd` listens.
2. The two sides run a **key exchange**: each contributes a secret, and both arrive at the same session keys, which nobody listening in can work out. From here on everything is encrypted.
3. **The server proves who it is.** Every server has a **host key**, a key pair made when it was installed (`/etc/ssh/ssh_host_ed25519_key`). It signs the exchange with the private half, and your ssh checks the public half against its record in `~/.ssh/known_hosts`.
4. **You prove who you are**, with a password or, better, with a key of your own.

Only then does a shell start.

On first contact there is no record to check against, so ssh asks:

```
The authenticity of host 'server (203.0.113.7)' can't be established.
ED25519 key fingerprint is: SHA256:f+nXUuXMtV2XCRzR4zCPsxyDjNoJNMebfZT4uX1749g
This key is not known by any other names.
Are you sure you want to continue connecting (yes/no/[fingerprint])?
```

A **fingerprint** is a hash of the host's public key. The question is innocent, since every first contact asks it, but your answer counts: `yes` writes the key into `known_hosts`, and it is trusted from then on. A cluster's documentation lists its fingerprints so that you can compare before you answer.",
        )
        .text(
            "A password has to travel to the server, can be guessed, and is seen by a server that has been broken into. A **key pair** has none of these faults. You make one on your laptop:

```bash
ssh-keygen -t ed25519
```

It writes two files into `~/.ssh`:

- `id_ed25519`, the **private key**. It never leaves your laptop.
- `id_ed25519.pub`, the **public key**: one line of text that anyone may see.

What one half signs, the other half can check. For a server to accept the pair, the public line must be in the file `~/.ssh/authorized_keys` *on the server*, in the home directory of the account you log in to. `ssh-copy-id server` appends it for you, asking for your password one last time; a cluster often has you paste it into a web portal instead.

A login then goes like this. Your ssh offers the public key. The server looks for it in `authorized_keys` and, if it is there, asks for proof. Your ssh signs the **session identifier**, a value that came out of the key exchange and differs for every connection, with the private key. The server checks the signature with the public key. The private key is never sent, and a recorded signature is worthless in any other connection.",
        )
        .figure(
            fig("ssh-auth"),
            "Press “ssh server” and step through a login. Then take the public key off the server, or give the server a new host key, and log in again. Press a file to let an attacker copy it.",
        )
        .goal(
            "keylogin",
            "A new server: your laptop has never seen it, and it does not know your key. Step through to see what ssh does, then change what you must and reach a successful key login.",
            fig("ssh-auth").set("pub", 0).set("known", "no"),
            "login=shell",
            "The server accepts a key only if its public half is a line of `~/.ssh/authorized_keys` in your account there. Until it is, the server refuses the key and ssh falls back to the next method, a password, if the server allows one at all. Many clusters do not, and then you read `Permission denied (publickey)`.

The first-time question was a separate matter: that was the server proving itself to you, and your `yes` put its host key into your `known_hosts`.",
        )
        .hint("Which file on the server lists the keys it accepts? One switch under the figure fills it. Then log in again.")
        .text(
            "When the host key a server shows is *not* the one in `known_hosts`, ssh refuses to go on:

```
@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@
@    WARNING: REMOTE HOST IDENTIFICATION HAS CHANGED!     @
@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@
IT IS POSSIBLE THAT SOMEONE IS DOING SOMETHING NASTY!
```

Either someone sits between you and the server and pretends to be it, or the server really has a new key: it was reinstalled, or its name or address now belongs to another machine, as happens with cloud machines that come and go. You cannot tell these apart from where you sit. Ask the admins or read their announcement, and only then remove the old line with `ssh-keygen -R server` and connect again.

Now the two halves of your own key. A stolen **public key** gives an attacker nothing: it can only check signatures. A stolen **private key** gives him everything, on every server that trusts it, unless it is protected by a **passphrase**. `ssh-keygen` asks for one and stores the private key encrypted with it, so a thief holds a file he must first crack.

So that you do not type the passphrase at every login, **ssh-agent** keeps the unlocked key in memory and signs when ssh asks it to:

```bash
ssh-add ~/.ssh/id_ed25519
```

You type the passphrase once, and `ssh-add -l` lists what the agent holds. A Mac always has an agent running, and `ssh-add --apple-use-keychain ~/.ssh/id_ed25519` also stores the passphrase in the Keychain. On a bare Linux machine start one with `eval \"$(ssh-agent -s)\"`.",
        )
        .multi(
            "files",
            "Tick every statement that is true of logging in with a key.",
            &[
                "The server's `~/.ssh/authorized_keys` must contain your public key.",
                "Your laptop's `~/.ssh/known_hosts` holds the public host keys of the servers you have accepted.",
                "During the login your private key travels to the server, encrypted.",
                "Someone who copies `id_ed25519.pub` can log in as you.",
                "Someone who copies an `id_ed25519` that has no passphrase can log in wherever its public half is authorised.",
                "Root on a server can recover your private key from a login you made there.",
            ],
            &[0, 1, 4],
            "Two files do the work, one on each machine. `authorized_keys` on the server lists the public keys that may log in to that account. `known_hosts` on your laptop lists the public host keys of the servers you said yes to.

The private key signs and stays where it is: the server receives a signature, never the key, so even root there has nothing to recover. The public key is safe to publish, since it can only check signatures. The private key file is the one thing to guard, and without a passphrase a copy of it is as good as the original.",
        )
        .number(
            "mode",
            "You copy your private key to a new laptop, and ssh refuses to use it:

```
Permissions 0644 for '/Users/sanne/.ssh/id_ed25519' are too open.
```

`ls -l` shows `-rw-r--r--`. Which octal mode do you give the file, so that you can read and write it and nobody else can do anything with it?",
            600.0,
            "",
            "`chmod 600 ~/.ssh/id_ed25519`: 6 is read (4) plus write (2) for the owner, then 0 for the group and 0 for everyone else. A private key that others can read is no longer private, so ssh ignores the file rather than use it.

The server is as strict from its side. `sshd` ignores `authorized_keys` if that file, `~/.ssh` or your home directory can be written by anyone but you, because whoever can write there can add a key of his own. The safe set is 700 for `~/.ssh`, and 600 for the private key and for `authorized_keys`; the `.pub` file may be 644. A key login that quietly falls back to a password on a new machine is nearly always this.",
        )
        .hint("Read is 4, write is 2, execute is 1; one digit each for the owner, the group and everyone else.")
        .text(
            "Typing `ssh -i ~/.ssh/id_ed25519_hpc sdevries@login.cluster.example` every time gets old. The file `~/.ssh/config` on your laptop gives a machine a short name and remembers the rest:

```
Host hpc
    HostName login.cluster.example
    User sdevries
    IdentityFile ~/.ssh/id_ed25519_hpc

Host *
    ServerAliveInterval 60
    ControlMaster auto
    ControlPath ~/.ssh/cm-%C
    ControlPersist 10m
```

Now `ssh hpc` is enough, and `scp`, `sftp`, `rsync` and `git` read the same file.

- `Host` starts a block and gives the patterns it applies to. They are matched against the name you type after `ssh`, and `*` matches anything.
- `HostName` is the real name or address. `User` is the account there; without it ssh uses your laptop's user name. `Port` is the port, if it is not 22. `IdentityFile` is the private key to offer.
- ssh reads the file from the top and, for each option, **keeps the first value it meets**. So specific blocks go first, and `Host *`, the defaults, goes last.
- `ServerAliveInterval 60` sends a small message through the connection after 60 s of silence. That keeps routers and firewalls from forgetting an idle connection, and after three unanswered ones, 180 s, ssh gives up instead of hanging for ever.
- `ControlMaster auto`, with a `ControlPath` for its socket, makes the first connection to a host a **master** that later ones share. The second `ssh hpc`, and every `scp` and `rsync`, is a new channel inside the connection that is already open: it starts at once and asks for nothing. `ControlPersist 10m` keeps the master open for ten minutes after you log out. On a cluster with two-factor login that is one code in the morning, not one for every command.

`ssh -G hpc` prints every option ssh would use for a name, without connecting.",
        )
        .text(
            "Every cluster has the same shape. From outside you can reach one or a few **login nodes**; a lone gateway machine is also called a **bastion** or jump host. Behind them, on a private network, are the **compute nodes** where jobs run, and those have no address your laptop can reach. Snellius, the Dutch national supercomputer that SURF runs in Amsterdam, is built this way, and so is a company's GPU cluster behind a bastion.

To get to a compute node you go *through* the login node:

```bash
ssh -J hpc node17
```

`-J` is **ProxyJump**. Your laptop connects to `hpc`, asks it to open a plain TCP connection onward to port 22 of `node17`, and then runs a second, complete ssh login to `node17` *inside* that pipe. Both logins are made by your laptop, with your laptop's key, and the login node only relays bytes it cannot read. In the config file it is one line, `ProxyJump hpc`.

The older way is `ssh -A hpc`, and from there `ssh node17`. `-A`, or `ForwardAgent yes`, lets the ssh on the login node ask the agent on your laptop for signatures. It works, and it is a risk on any machine you do not control: for as long as you are connected, root on that machine, or anyone who has taken over your account there, can use the same path and log in as you wherever your key is trusted. They cannot copy the key, but they do not need to. ProxyJump gives the login node nothing to misuse, so prefer it.

> Many clusters let you ssh into a compute node only while a job of yours runs on it.",
        )
        .figure(
            fig("ssh-config"),
            "A config file, and what ssh makes of each command with it. Pick a command, then press a line to switch it off and see what breaks.",
        )
        .goal(
            "jump",
            "With this file `ssh node17` fails. Press lines to switch them back on until it connects.",
            fig("ssh-config").set("cmd", "node17").set("off", "proxyjump,user"),
            "cmd=node17&works=1",
            "`node17` is a name that exists only inside the cluster, so your laptop cannot even look it up. The connection has to go through the login node, and that is the line `ProxyJump hpc`.

Then both logins must be made as `sdevries`. The block `Host hpc node*` applies to both names, so its `User` and `IdentityFile` serve the jump and the node alike. Without `User`, ssh offers your laptop's name, `sanne`, and the cluster answers `Permission denied`.

Patterns are matched against the name you typed. That is why `ssh gpu03` gets none of this: no pattern but `*` matches it.",
        )
        .hint("Two lines are off. One says how to get there, the other who you are there.")
        .text(
            "A Jupyter notebook or a TensorBoard on a compute node is a web server on a port of that node. Your browser cannot reach it: the node has no address outside the cluster, and often the server listens only on the node's own loopback address. ssh can carry the connection for you. This is **local port forwarding**:

```bash
ssh -L 8888:node17:8888 hpc
```

Read `-L A:host:B destination` as three parts and a place:

- **A**, the first number, is a port **on your laptop**. ssh listens there, on `127.0.0.1`, so only programs on your laptop can use it.
- **destination**, at the end, is the machine ssh logs in to. The tunnel runs from your laptop to its `sshd`.
- **host:B**, the middle and the last number, is where that `sshd` connects to, once for every connection that arrives at A. The name `host` is looked up **by the destination machine**, not by your laptop.

So a browser on your laptop that asks for `http://localhost:8888` reaches port 8888 of `node17`, as the login node sees it.

The last point decides everything. `-L 8888:localhost:8888 hpc` does not mean your laptop's localhost: it means the login node's own loopback. And a server that listens on `127.0.0.1` accepts connections from its own machine only, so the tunnel must *end* on that machine: `ssh -J hpc -L 8888:localhost:8888 node17`. A server that listens on `0.0.0.0` accepts connections on every address the machine has.

Jupyter and TensorBoard both listen on loopback unless told otherwise (`--ip=0.0.0.0`, `--bind_all`). Leave them that way on a shared cluster: on `0.0.0.0`, every other user of the cluster can connect to your notebook's port.

Two flags go with forwarding. `-N` runs no remote command, so the connection carries forwards and nothing else. `-f` sends ssh to the background once you are logged in. `ssh -fN -L 8888:node17:8888 hpc` gives you the tunnel and your terminal back.",
        )
        .figure(
            fig("ssh-forward").set("target", "localhost"),
            "The notebook listens on every address of node17, and this forward is refused. Read where, then repair it. Try each destination and each target.",
        )
        .goal(
            "loopback",
            "Now the notebook listens on `127.0.0.1` of node17 only, as Jupyter does unless told otherwise. Reach it without changing how it listens.",
            fig("ssh-forward").set("bind", "loopback"),
            "reached=1&bind=loopback",
            "`ssh -J hpc -L 8888:localhost:8888 node17`. A loopback listener accepts connections from its own machine only, so the connection that leaves the tunnel must start on node17. That means ssh must log in to node17, which from outside needs the jump through the login node, and the target is `localhost` *as node17 understands it*.

`-L 8888:node17:8888` fails even from node17 itself: the name `node17` is the node's network address, and nothing listens there.

This form is also the safe one. The notebook stays invisible to the rest of the cluster, and the whole path from your laptop to the node is encrypted. It works for anything bound to loopback: a database, a metrics page, a model server's admin port. No other way in exists.",
        )
        .hint("Which machine may connect to 127.0.0.1:8888 of node17? ssh has to end there, and the target is named as that machine names itself.")
        .word(
            "lflag",
            "TensorBoard runs on the compute node `gpu03`, on port 6006, listening on all addresses. Port 6006 on your laptop is taken, so you want it at `http://localhost:16006`. You log in to `hpc`. Write the `-L` flag.",
            &[
                "-L 16006:gpu03:6006",
                "16006:gpu03:6006",
                "-L 127.0.0.1:16006:gpu03:6006",
                "-L localhost:16006:gpu03:6006",
                "ssh -L 16006:gpu03:6006 hpc",
                "ssh hpc -L 16006:gpu03:6006",
                "ssh -N -L 16006:gpu03:6006 hpc",
                "ssh -fN -L 16006:gpu03:6006 hpc",
                "ssh -f -N -L 16006:gpu03:6006 hpc",
            ],
            "First the port on your laptop, 16006: that is where ssh listens and where your browser goes. Then the target as the login node sees it, `gpu03:6006`: the login node can look up `gpu03`, and TensorBoard listens on all of that node's addresses, so a connection from the login node is accepted. The two port numbers have nothing to do with each other; they are the same in most examples only because it is easy to remember.",
        )
        .hint("First the port on your laptop, then the host and port as the login node sees them.")
        .text(
            "Two relatives of `-L`:

- `-R A:host:B destination` is the reverse. The *destination* listens on port A, and a connection to it comes out on your side, to `host:B` as your laptop sees it. It lets a machine that nobody can reach offer a service to the far side.
- `-D 1080` makes ssh a **SOCKS proxy** on port 1080 of your laptop. A browser set to use it makes all its connections from the destination machine, so every web page inside the cluster is reachable without a forward for each.

Then there is the data. Three tools copy over ssh, and all of them read your config:

```bash
scp model.pt hpc:/scratch/sdevries/
sftp hpc
rsync -av --partial --progress data/ hpc:/scratch/sdevries/data/
```

`scp` copies files and stops there. `sftp` is an interactive session with `ls`, `get` and `put`. **rsync** is the one to learn, and it must be installed on both machines. It compares the two sides first and sends only the files whose size or modification time differ, and of a changed file only the parts that changed. `-a` (archive) recurses and keeps permissions, times and symlinks; `-v` names each file; `--partial` keeps a half-sent file, so that the next run does not start that file from zero; `--progress` shows the speed. Run the same command again after a dropped connection and it carries on from where it stopped.

`-n` makes it a rehearsal: rsync lists what it would do and copies nothing. Use it before any run with `--delete`, which removes from the destination whatever the source does not have.

> The rsync that comes with macOS is not the current one from the rsync project. `brew install rsync` gets you that.

One character changes what rsync does: a slash at the end of the source.",
        )
        .choice(
            "slash",
            "`photos` is a directory that holds `a.jpg`. On `hpc`, the directory `/backup` exists and is empty. What do these two commands create there?

```
rsync -a photos  hpc:/backup/
rsync -a photos/ hpc:/backup/
```",
            &[
                "Both create `/backup/photos/a.jpg`.",
                "The first creates `/backup/photos/a.jpg`, the second `/backup/a.jpg`.",
                "The first creates `/backup/a.jpg`, the second `/backup/photos/a.jpg`.",
                "Both create `/backup/a.jpg`.",
            ],
            1,
            "Without the slash the source is the directory itself, so it arrives as a directory: `/backup/photos/a.jpg`. With the slash the source is the directory's *contents*, and they land directly in the destination: `/backup/a.jpg`. A slash at the end of the destination changes nothing.

The dangerous case is `--delete`, which removes from the destination everything the source does not have. `rsync -a --delete data hpc:/scratch/sdevries/data/`, without the slash, only leaves a stray `data/data/` beside the old files. `rsync -a --delete data/ hpc:/scratch/sdevries/`, with the slash and the destination one level too high, makes `/scratch/sdevries/` a copy of `data` and deletes everything else you had there. Rehearse with `-n` first.",
        )
        .about(
            "uplink",
            "You must upload a dataset of 50 GB (50 × 10⁹ bytes) from home. Your connection uploads at 100 Mbit/s. How many minutes does it take at full speed?",
            upload_minutes,
            1.5,
            "minutes",
            "Network speeds are in **bits** per second and sizes in bytes: 100 Mbit/s is 12.5 MB/s. 50 × 10⁹ bytes × 8 = 4 × 10¹¹ bits, and 4 × 10¹¹ bits ÷ 10⁸ bits per second = 4 000 s, about 67 minutes.

On a 1 Gbit/s fibre uplink the same upload takes 400 s, under 7 minutes, provided the disks at both ends keep up with 125 MB/s. Both are too long to trust to an unbroken connection, which is what `--partial` is for, and what the rest of this lesson is about.",
        )
        .hint("Turn the bytes into bits first: multiply by 8.")
        .about(
            "smallfiles",
            "A dataset is 300 000 small files of 4 KiB each. A tool that waits for the server's answer after every file pays at least one round trip per file, and your round trip to the cluster takes 10 ms. How many minutes go on waiting alone?",
            waiting_minutes,
            0.5,
            "minutes",
            "300 000 × 10 ms = 3 000 s = 50 minutes of waiting, for 300 000 × 4 096 bytes ≈ 1.2 GB of data that the 100 Mbit/s line carries in about 100 seconds. With many small files the count sets the time, not the size. `scp -r` and `sftp` work this way, with more than one exchange for each file.

The cure is to send one stream in place of 300 000 conversations:

```bash
tar cf - data | ssh hpc 'tar xf - -C /scratch/sdevries'
```

The first `tar` writes an archive of `data` to its standard output (`-f -`). The pipe feeds it to ssh, which hands it to a second `tar` on the cluster, and that one unpacks it under the directory given by `-C`. Nothing waits for an answer per file. Use rsync afterwards to keep the two sides in step.

The count hurts again later: a cluster's file system handles one file of 1.2 GB far better than 300 000 small ones, which is one reason datasets are packed into shards or Parquet files.",
        )
        .hint("Count the files, not the bytes: one wait of 10 ms for each.")
        .text(
            "Now the failure everyone meets once. You log in, start `python train.py`, close the laptop, and in the morning the job is gone. Nothing crashed. This is the processes lesson at work.

Your shell on the remote machine runs on a **pseudo-terminal** that `sshd` made for the connection. When the connection goes, `sshd` closes that terminal, and the kernel sends **SIGHUP**, the hang-up signal, to the shell that owned it. The shell passes SIGHUP on to every job it started, and exits. A program that has made no arrangement for SIGHUP dies of it.

There are two crude ways out. `nohup python train.py &` starts the program with SIGHUP ignored, and sends its output to the file `nohup.out`, since there will be no terminal to print on. `disown` in bash takes a job that is already running off the shell's list, so that the shell does not pass SIGHUP on to it. Both leave you with a process you can no longer talk to.

The proper answer is **tmux**, a terminal multiplexer. `tmux` starts a **server** process on the remote machine that belongs to no connection. The server makes pseudo-terminals of its own, and your shells run on those. What you look at is a **client** that draws the server's terminals over your ssh connection. When the connection drops, only the client dies.

```bash
tmux new -s train
```

starts a session named `train` and puts you in it. **Ctrl-b d** (press Ctrl-b, let go, press d) detaches: the session runs on and you are back in the login shell. `tmux ls` lists the sessions, and `tmux attach -t train` puts you in front of it again, from any connection, days later.",
        )
        .figure(
            fig("ssh-tmux"),
            "Start the training in the plain shell and let the Wi-Fi drop: watch who receives SIGHUP. Then do the same with nohup, and inside tmux.",
        )
        .goal(
            "survive",
            "The Wi-Fi will drop once. Finish connected again, with the training still running and its terminal in front of you.",
            fig("ssh-tmux"),
            "job=running&dropped=1&attached=1",
            "Inside tmux the training's parent is a shell on a terminal that the tmux server owns. The drop takes away the terminal of your connection: SIGHUP goes to the login shell, from it to the tmux client, and stops there. The server was never part of that session, so nothing signals it or anything below it. After connecting again, `tmux attach -t train` starts a new client, and you see the output as if you had never left.

With `nohup` the job survives too, but there is nothing to attach to: you read `nohup.out`, and you can never again type into the program.",
        )
        .hint("Choose tmux first, then start the training, and only then let the connection drop.")
        .text(
            "Inside tmux every command starts with the prefix **Ctrl-b**:

- `c` opens a new **window**, a terminal that fills the screen; `n` and `p` go to the next and the previous one;
- `%` splits the window into two **panes** side by side, `\"` into one above the other, and the arrow keys move between panes;
- `[` enters scroll mode: the arrows and PgUp move through the history, `q` leaves it;
- `d` detaches.

`screen` is the older program of the same kind (`screen -S train`, Ctrl-a d, `screen -r train`); use it where tmux is missing.

Two cautions. A tmux session lives in the memory of one machine: it does not survive a reboot, and if a cluster's login address spreads users over several login nodes, tomorrow's `tmux ls` may be asked on another node and find nothing. Note which node you were on, and ssh to that one. And on a cluster, tmux on the login node is for your editor, your shells and watching the queue. A long training job belongs in the **scheduler**, which runs it on a compute node with no terminal at all; that is a later course.

A few small things save hours:

- `ssh hpc uptime` runs one command and returns. The command's exit status becomes ssh's own (255 means ssh itself failed), so it works in scripts.
- A command that needs a terminal, such as `htop` or `tmux attach`, needs `-t`: `ssh -t hpc tmux attach -t train`.
- When a session hangs and no key does anything, press Enter, then `~.` (tilde, dot): the ssh client ends the connection itself.
- `ssh -v hpc` prints every stage of the login from the start of this lesson: the connection, the host key, each key offered and what the server said to it. Read it before guessing why a login fails.
- `mosh` replaces the interactive session with one that survives sleep and a change of network; it needs `mosh-server` on the far side and cannot forward ports.",
        )
        .text(
            "**What you can do now**

- Say what each stage of `ssh server` does, and what the first-time question and the changed-host-key warning mean.
- Set up a key pair with a passphrase and an agent, put the public half where the server looks for it, and give the files the permissions ssh insists on.
- Write a `~/.ssh/config` that reaches a compute node through a login node with one short command and one login.
- Forward a port to a notebook on a compute node, and say on which machine the middle of `-L` is looked up.
- Copy data with rsync, estimate how long it takes, and pack many small files into one stream.
- Keep work alive through a dropped connection with tmux, and explain with SIGHUP why it would otherwise die.

Next: systemd, logs and services that stay up.",
        )
}

// A key login, step by step.

/// How a login ended, if it has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Login {
    Going,
    Shell,
    Password,
    Warning,
}

/// A file a login reads, which an attacker may get a copy of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KeyFile {
    Private,
    Public,
    KnownHosts,
    HostKey,
    Authorized,
}

impl KeyFile {
    const ALL: [Self; 5] = [
        Self::Private,
        Self::Public,
        Self::KnownHosts,
        Self::HostKey,
        Self::Authorized,
    ];

    fn key(self) -> &'static str {
        match self {
            Self::Private => "private",
            Self::Public => "public",
            Self::KnownHosts => "known",
            Self::HostKey => "host",
            Self::Authorized => "authorized",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Private => "id_ed25519",
            Self::Public => "id_ed25519.pub",
            Self::KnownHosts => "known_hosts",
            Self::HostKey => "ssh_host_ed25519_key",
            Self::Authorized => "authorized_keys",
        }
    }

    fn named(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|file| file.key() == key)
    }
}

/// The letter a host key goes by in the drawing.
fn letter(key: u8) -> char {
    if key == 0 { 'A' } else { 'B' }
}

/// A key login in its five messages, beside the files each side reads.
#[derive(Clone, Debug)]
pub struct AuthSim {
    /// The public key is a line of the server's `authorized_keys`.
    authorised: bool,
    /// The host key the server has now: 0, or 1 once it was reinstalled.
    host: u8,
    /// The host key the laptop's `known_hosts` holds for the server.
    known: Option<u8>,
    passphrase: bool,
    /// The file an attacker has a copy of.
    stolen: Option<KeyFile>,
    /// How many of the five messages have gone.
    stage: u8,
    /// ssh waits for an answer to the first-time question.
    asking: bool,
    /// The host key was accepted during this login.
    accepted: bool,
    end: Login,
}

impl AuthSim {
    /// `pub` 0 starts without the public key on the server, `known` "no"
    /// with an empty `known_hosts`, `host` 1 with a reinstalled server,
    /// `pass` 1 with a passphrase, and `steal` with a file already copied.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            authorised: spec.whole("pub", 1) != 0,
            host: u8::from(spec.flag("host")),
            known: (spec.text("known", "yes") != "no").then_some(0),
            passphrase: spec.flag("pass"),
            stolen: KeyFile::named(spec.text("steal", "")),
            stage: 0,
            asking: false,
            accepted: false,
            end: Login::Going,
        }
    }

    fn restart(&mut self) {
        self.stage = 0;
        self.asking = false;
        self.accepted = false;
        self.end = Login::Going;
    }

    /// The next message of the login, or a new start once it has ended.
    fn step(&mut self) {
        if self.end != Login::Going {
            if self.end == Login::Warning {
                // `ssh-keygen -R server`: the stale line goes.
                self.known = None;
            }
            self.restart();
            return;
        }
        match self.stage {
            0 => self.stage = 1,
            1 => {
                self.stage = 2;
                match self.known {
                    None => self.asking = true,
                    Some(known) if known != self.host => self.end = Login::Warning,
                    Some(_) => {}
                }
            }
            2 => {
                if self.asking {
                    self.asking = false;
                    self.accepted = true;
                    self.known = Some(self.host);
                }
                self.stage = 3;
            }
            3 => {
                self.stage = 4;
                if !self.authorised {
                    self.end = Login::Password;
                }
            }
            _ => {
                self.stage = 5;
                self.end = Login::Shell;
            }
        }
    }

    /// Whether the attacker, with the file he copied, can log in as you.
    fn attacker_in(&self) -> bool {
        self.stolen == Some(KeyFile::Private) && self.authorised && !self.passphrase
    }

    /// What the copied file gives the attacker: in short for the drawing,
    /// and in full for the readout.
    fn threat(&self) -> Option<(String, String)> {
        let file = self.stolen?;
        let name = file.name();
        let (short, full) = match file {
            KeyFile::Public => (
                "the attacker cannot log in.",
                "he cannot log in, because a public key checks signatures and cannot make one.",
            ),
            KeyFile::Private if !self.authorised => (
                "no server accepts this key yet.",
                "he cannot log in here, because no authorized_keys holds its public half yet.",
            ),
            KeyFile::Private if self.passphrase => (
                "useless until he guesses the passphrase.",
                "he holds it encrypted and cannot log in until he guesses the passphrase, which gives you time to take the public key off the server.",
            ),
            KeyFile::Private => (
                "the attacker can log in as you.",
                "he can log in as you on every server whose authorized_keys holds its public half.",
            ),
            KeyFile::KnownHosts => (
                "the attacker cannot log in.",
                "he cannot log in, because it lists only the public host keys of servers you have visited.",
            ),
            KeyFile::Authorized => (
                "the attacker cannot log in.",
                "he cannot log in, because it holds public keys and nothing else.",
            ),
            KeyFile::HostKey => (
                "he can pose as the server to you.",
                "he cannot log in as you, but he can pose as the server without any warning from ssh, so the admins must replace the host key.",
            ),
        };
        Some((
            format!("A copy of {name}: {short}"),
            format!("An attacker has a copy of {name}: {full}"),
        ))
    }

    /// The five messages: whether the laptop sends it, and what it says
    /// as things stand.
    fn messages(&self) -> [(bool, String); 5] {
        let host = letter(self.host);
        let shown = if self.stage < 2 {
            "the server shows its host key, signed".to_owned()
        } else if self.asking {
            format!("host key {host}, signed: not in known_hosts. Trust it?")
        } else if self.accepted {
            format!("host key {host}, signed: you said yes, now in known_hosts")
        } else if self.end == Login::Warning {
            format!(
                "host key {host}, signed: but known_hosts says {}",
                self.known.map_or('?', letter)
            )
        } else {
            format!("host key {host}, signed: it matches known_hosts")
        };
        let answer = if self.stage < 4 {
            "the server looks in authorized_keys"
        } else if self.authorised {
            "it is in authorized_keys: prove it, sign this session"
        } else {
            "it is not in authorized_keys: key refused"
        };
        [
            (
                true,
                "TCP to port 22, key exchange: an encrypted channel".to_owned(),
            ),
            (false, shown),
            (true, "may I log in with this public key?".to_owned()),
            (false, answer.to_owned()),
            (true, "the signature, made with the private key".to_owned()),
        ]
    }

    /// The line under the messages: how the login stands.
    fn verdict(&self) -> (&'static str, &'static str) {
        match self.end {
            Login::Shell => ("Logged in: the server checked the signature.", "lf-good"),
            Login::Password => ("Key refused: ssh falls back to a password.", "lf-warn"),
            Login::Warning => ("REMOTE HOST IDENTIFICATION HAS CHANGED", "lf-bad"),
            Login::Going if self.asking => {
                ("Are you sure you want to continue connecting?", "lf-accent")
            }
            Login::Going if self.stage == 0 => ("No login is running.", "lf-muted"),
            Login::Going => ("The login is under way.", "lf-muted"),
        }
    }

    fn file_box(&self, svg: &mut Svg, file: KeyFile, (x, y): (f64, f64), class: &str, what: &str) {
        let stolen = self.stolen == Some(file);
        let label = format!(
            "{}: {what}. {}",
            file.name(),
            if stolen {
                "An attacker has a copy; press to take it back"
            } else {
                "Press to let an attacker copy it"
            }
        );
        svg.hit(&format!("steal:{}", file.key()), &label, |s| {
            let class = if stolen {
                format!("{class} lf-chosen")
            } else {
                class.to_owned()
            };
            s.rect((x, y, 180.0, 36.0), 5.0, &class);
            s.text((x + 8.0, y + 15.0), "lf-mono lf-small lf-bold", file.name());
            s.text((x + 8.0, y + 29.0), "lf-small lf-muted", what);
            if stolen {
                s.text((x + 174.0, y + 15.0), "lf-end lf-tiny lf-bad", "copied");
            }
        });
    }
}

impl Figure for AuthSim {
    fn size(&self) -> (u32, u32) {
        (400, 306)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let host_class = |key: u8| if key == 0 { "lf-c4" } else { "lf-c5" };
        svg.text(
            (100.0, 13.0),
            "lf-mid lf-small lf-bold",
            "your laptop, in ~/.ssh",
        );
        svg.text((300.0, 13.0), "lf-mid lf-small lf-bold", "the server");
        svg.rect((4.0, 20.0, 192.0, 132.0), 8.0, "lf-soft");
        svg.rect((204.0, 20.0, 192.0, 132.0), 8.0, "lf-soft");
        self.file_box(
            &mut svg,
            KeyFile::Private,
            (10.0, 26.0),
            "lf-c1",
            if self.passphrase {
                "private key · passphrase set"
            } else {
                "private key · no passphrase"
            },
        );
        self.file_box(
            &mut svg,
            KeyFile::Public,
            (10.0, 68.0),
            "lf-c2",
            "public key · safe to show",
        );
        let (known_class, known_text) = match self.known {
            Some(key) => (host_class(key), format!("server: host key {}", letter(key))),
            None => ("lf-box", "no line for this server".to_owned()),
        };
        self.file_box(
            &mut svg,
            KeyFile::KnownHosts,
            (10.0, 110.0),
            known_class,
            &known_text,
        );
        svg.rect((210.0, 26.0, 180.0, 36.0), 5.0, "lf-box");
        svg.text((218.0, 41.0), "lf-mono lf-small lf-bold", "sshd");
        svg.text((218.0, 55.0), "lf-small lf-muted", "listens on port 22");
        self.file_box(
            &mut svg,
            KeyFile::HostKey,
            (210.0, 68.0),
            host_class(self.host),
            &format!("/etc/ssh · host key {}", letter(self.host)),
        );
        self.file_box(
            &mut svg,
            KeyFile::Authorized,
            (210.0, 110.0),
            if self.authorised { "lf-c2" } else { "lf-box" },
            if self.authorised {
                "~/.ssh · your public key"
            } else {
                "~/.ssh · no key of yours"
            },
        );
        // The messages: an arrow to the right is the laptop speaking.
        for (at, (from_laptop, text)) in self.messages().into_iter().enumerate() {
            let number = u8::try_from(at + 1).unwrap_or(u8::MAX);
            let y = 174.0 + 19.0 * at as f64;
            let failed =
                number == self.stage && matches!(self.end, Login::Warning | Login::Password);
            let (line, words) = if number > self.stage {
                ("lf-line lf-thin lf-dash", "lf-small lf-muted")
            } else if failed {
                ("lf-bad-line", "lf-small lf-bold lf-bad")
            } else if number == self.stage && self.end == Login::Going {
                ("lf-accent-line", "lf-small lf-bold")
            } else {
                ("lf-line", "lf-small")
            };
            let (from, to) = if from_laptop {
                (8.0, 40.0)
            } else {
                (40.0, 8.0)
            };
            svg.arrow((from, y - 4.0), (to, y - 4.0), line);
            svg.text((48.0, y), words, &text);
        }
        let (verdict, class) = self.verdict();
        svg.text((200.0, 276.0), &format!("lf-mid lf-bold {class}"), verdict);
        match self.threat() {
            Some((short, _)) => svg.text(
                (200.0, 296.0),
                if self.attacker_in() {
                    "lf-mid lf-small lf-bad"
                } else {
                    "lf-mid lf-small"
                },
                &short,
            ),
            None => svg.text(
                (200.0, 296.0),
                "lf-mid lf-small lf-muted",
                "Press a file to let an attacker copy it.",
            ),
        };
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let next = match self.end {
            Login::Warning => "ssh-keygen -R server",
            Login::Shell | Login::Password => "Start again",
            Login::Going if self.asking => "Answer yes",
            Login::Going if self.stage == 0 => "ssh server",
            Login::Going => "Next",
        };
        vec![
            button("step", next, true),
            toggle(
                "pub",
                "Public key in the server's authorized_keys",
                self.authorised,
            ),
            toggle("host", "Server reinstalled: a new host key", self.host == 1),
            toggle("pass", "Passphrase on the private key", self.passphrase),
        ]
    }

    fn act(&mut self, action: &Action) {
        match action.pressed() {
            Some("step") => self.step(),
            Some("pub") => {
                self.authorised = !self.authorised;
                self.restart();
            }
            Some("host") => {
                self.host ^= 1;
                self.restart();
            }
            Some("pass") => self.passphrase = !self.passphrase,
            _ => {}
        }
        if let Some(file) = action.hit("steal:").and_then(KeyFile::named) {
            self.stolen = (self.stolen != Some(file)).then_some(file);
        }
    }

    fn readout(&self) -> String {
        let host = letter(self.host);
        let login = match (self.end, self.stage) {
            (Login::Shell, _) => "The key login succeeded: the server found your public key in authorized_keys and checked the signature your private key made.".to_owned(),
            (Login::Password, _) => "The server refused the key, because your public key is not in its authorized_keys: ssh falls back to asking for a password.".to_owned(),
            (Login::Warning, _) => format!(
                "ssh stopped with REMOTE HOST IDENTIFICATION HAS CHANGED: the server showed host key {host}, but known_hosts holds {}. That is innocent if the server was reinstalled, and an attack if it was not.",
                self.known.map_or('?', letter)
            ),
            (Login::Going, 0) => format!(
                "No login is running: the server's authorized_keys {} your public key, the server's host key is {host}, and known_hosts {}.",
                if self.authorised { "holds" } else { "does not hold" },
                match self.known {
                    Some(key) => format!("holds host key {}", letter(key)),
                    None => "has no line for the server".to_owned(),
                }
            ),
            (Login::Going, 1) => "Message 1 of 5: a TCP connection to port 22 and a key exchange have made an encrypted channel.".to_owned(),
            (Login::Going, 2) if self.asking => format!(
                "Message 2 of 5: the server showed host key {host}, which known_hosts does not hold, so ssh asks whether to trust it."
            ),
            (Login::Going, 2) => format!(
                "Message 2 of 5: the server showed host key {host}, signed, and it matches the line in known_hosts."
            ),
            (Login::Going, 3) => "Message 3 of 5: the laptop offers its public key.".to_owned(),
            (Login::Going, _) => "Message 4 of 5: the server found the public key in authorized_keys and asks for a signature over this session.".to_owned(),
        };
        match self.threat() {
            Some((_, full)) => format!("{login} {full}"),
            None => login,
        }
    }

    fn reached(&self, goal: &str) -> bool {
        let login = match (self.end, self.asking) {
            (Login::Shell, _) => "shell",
            (Login::Password, _) => "password",
            (Login::Warning, _) => "warning",
            (Login::Going, true) => "asking",
            (Login::Going, false) => "none",
        };
        all_wanted(goal, |key, want| match key {
            "login" => want == login,
            "pub" => (want == "1") == self.authorised,
            "known" => (want == "1") == (self.known == Some(self.host)),
            "pass" => (want == "1") == self.passphrase,
            "stolen" => want == self.stolen.map_or("none", KeyFile::key),
            "attacker" => (want == "1") == self.attacker_in(),
            _ => false,
        })
    }
}

// A config file, resolved as ssh resolves it.

/// The file of the figure: an option and its value, or `Host` and its
/// patterns.
const CONFIG: [(&str, &str); 12] = [
    ("Host", "hpc"),
    ("HostName", "login.cluster.example"),
    ("Host", "node*"),
    ("ProxyJump", "hpc"),
    ("Host", "hpc node*"),
    ("User", "sdevries"),
    ("IdentityFile", "~/.ssh/id_ed25519_hpc"),
    ("Host", "*"),
    ("ServerAliveInterval", "60"),
    ("ControlMaster", "auto"),
    ("ControlPath", "~/.ssh/cm-%C"),
    ("ControlPersist", "10m"),
];

/// The names the figure's commands give ssh.
const COMMANDS: [&str; 3] = ["hpc", "node17", "gpu03"];
/// The user on the laptop, whose name ssh takes when no `User` is set.
const LAPTOP_USER: &str = "sanne";
/// The account on the cluster, the one name its login node has outside,
/// and the key its `authorized_keys` holds.
const ACCOUNT: &str = "sdevries";
const LOGIN_HOST: &str = "login.cluster.example";
const CLUSTER_KEY: &str = "~/.ssh/id_ed25519_hpc";

/// Whether a `Host` pattern (with at most one `*`) matches a name.
fn matches(pattern: &str, name: &str) -> bool {
    match pattern.split_once('*') {
        None => pattern == name,
        Some((head, tail)) => {
            name.len() >= head.len() + tail.len() && name.starts_with(head) && name.ends_with(tail)
        }
    }
}

/// What ssh will use for a name, after reading the config.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Resolved {
    hostname: String,
    user: String,
    /// `None`: the default keys are tried.
    identity: Option<String>,
    jump: Option<String>,
    alive: Option<String>,
    /// `ControlMaster auto` with a `ControlPath`: connections are shared.
    shared: bool,
    persist: Option<String>,
}

/// How a connection attempt ends.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Fate {
    Connects,
    /// The laptop cannot find a machine of this name.
    NoName(String),
    /// A login as `who` at `at` was refused: for the account, or (with
    /// `key`) for the key offered.
    Denied {
        who: String,
        at: String,
        key: bool,
    },
}

/// A small `~/.ssh/config` and the commands it serves.
#[derive(Clone, Debug)]
pub struct ConfigSim {
    /// The lines that are commented out.
    off: [bool; CONFIG.len()],
    /// Which of [`COMMANDS`] is typed.
    cmd: usize,
}

impl ConfigSim {
    /// `cmd` is the name typed (`hpc`, `node17`, `gpu03`) and `off` the
    /// options that start commented out, as lower-case names with commas.
    pub fn new(spec: &FigureSpec) -> Self {
        let mut off = [false; CONFIG.len()];
        for name in spec.text("off", "").split(',') {
            for (at, (option, _)) in CONFIG.iter().enumerate() {
                if *option != "Host" && option.eq_ignore_ascii_case(name.trim()) {
                    off[at] = true;
                }
            }
        }
        Self {
            off,
            cmd: COMMANDS
                .iter()
                .position(|c| *c == spec.text("cmd", "hpc"))
                .unwrap_or(0),
        }
    }

    fn name(&self) -> &'static str {
        COMMANDS[self.cmd]
    }

    /// Whether line `at` sits in a block whose `Host` matches `name`.
    fn applies(at: usize, name: &str) -> bool {
        CONFIG[..=at]
            .iter()
            .rev()
            .find(|(option, _)| *option == "Host")
            .is_some_and(|(_, patterns)| patterns.split_whitespace().any(|p| matches(p, name)))
    }

    /// The config read from the top for `name`: for each option, the
    /// first value met in a block that applies.
    fn resolve(&self, name: &str) -> Resolved {
        let mut got: Vec<(&str, &str)> = Vec::new();
        for (at, (option, value)) in CONFIG.iter().enumerate() {
            if *option != "Host"
                && !self.off[at]
                && Self::applies(at, name)
                && !got.iter().any(|(o, _)| o == option)
            {
                got.push((option, value));
            }
        }
        let get = |option: &str| {
            got.iter()
                .find(|(o, _)| *o == option)
                .map(|(_, value)| (*value).to_owned())
        };
        Resolved {
            hostname: get("HostName").unwrap_or_else(|| name.to_owned()),
            user: get("User").unwrap_or_else(|| LAPTOP_USER.to_owned()),
            identity: get("IdentityFile"),
            jump: get("ProxyJump"),
            alive: get("ServerAliveInterval"),
            shared: get("ControlMaster").is_some() && get("ControlPath").is_some(),
            persist: get("ControlPersist"),
        }
    }

    /// Whether the cluster lets this login in.
    fn login(to: &Resolved) -> Fate {
        let denied = |key| Fate::Denied {
            who: to.user.clone(),
            at: to.hostname.clone(),
            key,
        };
        if to.user != ACCOUNT {
            denied(false)
        } else if to.identity.as_deref() != Some(CLUSTER_KEY) {
            denied(true)
        } else {
            Fate::Connects
        }
    }

    /// A connection straight from the laptop: only the login node has a
    /// name out there.
    fn direct(to: &Resolved) -> Fate {
        if to.hostname == LOGIN_HOST {
            Self::login(to)
        } else {
            Fate::NoName(to.hostname.clone())
        }
    }

    /// How `ssh name` ends. A jump is a whole login of its own, read
    /// from the same file; from the jump host every node can be found.
    fn fate(&self, name: &str) -> Fate {
        let to = self.resolve(name);
        match &to.jump {
            Some(jump) => match Self::direct(&self.resolve(jump)) {
                Fate::Connects => Self::login(&to),
                failed => failed,
            },
            None => Self::direct(&to),
        }
    }

    /// The jump host as ssh will address it.
    fn through(&self, to: &Resolved) -> Option<String> {
        let jump = self.resolve(to.jump.as_deref()?);
        Some(format!("{}@{}", jump.user, jump.hostname))
    }

    fn key_shown(to: &Resolved) -> String {
        to.identity
            .clone()
            .unwrap_or_else(|| "the defaults (~/.ssh/id_ed25519, …)".to_owned())
    }

    fn sharing(to: &Resolved) -> String {
        let shared = match (to.shared, &to.persist) {
            (false, _) => "a new login every time".to_owned(),
            (true, None) => "shared while a session is open".to_owned(),
            (true, Some(time)) => format!("shared, kept {time} after logout"),
        };
        match &to.alive {
            Some(seconds) => format!("{shared} · keepalive {seconds} s"),
            None => format!("{shared} · no keepalive"),
        }
    }

    /// Whether the command connects, and how or why not, in a sentence
    /// each.
    fn outcome(&self) -> (&'static str, String) {
        let fails = "It fails.";
        match self.fate(self.name()) {
            Fate::Connects if self.resolve(self.name()).jump.is_some() => (
                "It connects.",
                "It goes through the login node, by ProxyJump.".to_owned(),
            ),
            Fate::Connects => (
                "It connects.",
                "It goes straight to the login node.".to_owned(),
            ),
            Fate::NoName(host) => (
                fails,
                format!("Your laptop cannot find a machine called {host}."),
            ),
            Fate::Denied { key: true, .. } => (
                fails,
                "Permission denied (publickey): the wrong key was offered.".to_owned(),
            ),
            Fate::Denied { who, at, .. } => {
                (fails, format!("{who}@{at}: Permission denied (publickey)."))
            }
        }
    }
}

impl Figure for ConfigSim {
    fn size(&self) -> (u32, u32) {
        (400, 338)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let name = self.name();
        svg.text(
            (200.0, 13.0),
            "lf-mid lf-small lf-muted",
            "~/.ssh/config on your laptop · press a line to switch it off",
        );
        for (at, (option, value)) in CONFIG.iter().enumerate() {
            let y = 30.0 + 15.0 * at as f64;
            let applies = Self::applies(at, name);
            if *option == "Host" {
                svg.text(
                    (10.0, y),
                    if applies {
                        "lf-mono lf-small lf-bold lf-accent"
                    } else {
                        "lf-mono lf-small lf-bold"
                    },
                    &format!("Host {value}"),
                );
                if applies {
                    svg.text(
                        (390.0, y),
                        "lf-end lf-small lf-accent",
                        &format!("applies to {name}"),
                    );
                }
                continue;
            }
            let off = self.off[at];
            let label = format!(
                "{option} {value}: {}",
                if off {
                    "switched off. Press to switch it on"
                } else {
                    "on. Press to switch it off"
                }
            );
            svg.hit(&format!("line:{at}"), &label, |s| {
                s.rect((6.0, y - 11.0, 388.0, 15.0), 3.0, "lf-clear");
                let text = if off {
                    format!("# {option} {value}")
                } else {
                    format!("{option} {value}")
                };
                s.text(
                    (34.0, y),
                    if off || !applies {
                        "lf-mono lf-small lf-muted"
                    } else {
                        "lf-mono lf-small"
                    },
                    &text,
                );
            });
        }
        svg.line((6.0, 204.0), (394.0, 204.0), "lf-rule");
        let to = self.resolve(name);
        svg.text((10.0, 222.0), "lf-bold", &format!("ssh {name} does this:"));
        let rows = [
            ("log in as", format!("{}@{}, port 22", to.user, to.hostname)),
            ("with key", Self::key_shown(&to)),
            (
                "through",
                self.through(&to)
                    .unwrap_or_else(|| "nothing: straight from the laptop".to_owned()),
            ),
            ("connection", Self::sharing(&to)),
        ];
        for (at, (label, value)) in rows.iter().enumerate() {
            let y = 240.0 + 16.0 * at as f64;
            svg.text((10.0, y), "lf-small lf-muted", label);
            svg.text((84.0, y), "lf-small", value);
        }
        let works = self.fate(name) == Fate::Connects;
        let (verdict, why) = self.outcome();
        svg.text(
            (10.0, 312.0),
            if works {
                "lf-bold lf-good"
            } else {
                "lf-bold lf-bad"
            },
            verdict,
        );
        svg.text((10.0, 329.0), "lf-small", &why);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "cmd",
                "Command",
                &["ssh hpc", "ssh node17", "ssh gpu03"],
                self.cmd,
            ),
            button(
                "all",
                "Switch every line on",
                self.off.iter().any(|off| *off),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(cmd) = action.picked("cmd") {
            self.cmd = cmd.min(COMMANDS.len() - 1);
        }
        if action.pressed() == Some("all") {
            self.off = [false; CONFIG.len()];
        }
        if let Some(at) = action.hit("line:").and_then(|at| at.parse::<usize>().ok())
            && at < CONFIG.len()
            && CONFIG[at].0 != "Host"
        {
            self.off[at] = !self.off[at];
        }
    }

    fn readout(&self) -> String {
        let name = self.name();
        let to = self.resolve(name);
        let through = match self.through(&to) {
            Some(jump) => format!("through {jump}"),
            None => "straight from the laptop".to_owned(),
        };
        let full = match (&to.jump, &to.identity) {
            (None, Some(key)) => format!(
                " Without the file you would type: ssh -i {key} {}@{}.",
                to.user, to.hostname
            ),
            _ => String::new(),
        };
        let (verdict, why) = self.outcome();
        format!(
            "With this file, ssh {name} logs in as {}@{} on port 22 with {}, {through}; the connection is {}. {verdict} {why}{full}",
            to.user,
            to.hostname,
            match &to.identity {
                Some(key) => format!("the key {key}"),
                None => "the default keys".to_owned(),
            },
            Self::sharing(&to).replace(" · ", ", with "),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let to = self.resolve(self.name());
        all_wanted(goal, |key, want| match key {
            "cmd" => want == self.name(),
            "works" => (want == "1") == (self.fate(self.name()) == Fate::Connects),
            "jump" => (want == "1") == to.jump.is_some(),
            "user" => want == to.user,
            "shared" => (want == "1") == to.shared,
            _ => false,
        })
    }
}

// A port forward, routed hop by hop.

/// The machine ssh logs in to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Dest {
    /// `hpc`, the login node.
    Login,
    /// `node17`, straight from the laptop.
    Node,
    /// `node17`, through the login node (`-J hpc`).
    Jump,
}

impl Dest {
    const ALL: [Self; 3] = [Self::Login, Self::Node, Self::Jump];

    fn key(self) -> &'static str {
        match self {
            Self::Login => "login",
            Self::Node => "node",
            Self::Jump => "jump",
        }
    }
}

/// One of the three machines of the drawing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    Laptop,
    Login,
    Node,
}

impl Place {
    fn name(self) -> &'static str {
        match self {
            Self::Laptop => "the laptop",
            Self::Login => "the login node",
            Self::Node => "node17",
        }
    }
}

/// The way a browser's request takes through a forward.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Route {
    /// Each hop in words, and whether it went through.
    hops: Vec<(String, bool)>,
    /// The machine whose sshd the tunnel comes out of.
    exit: Option<Place>,
    /// The machine that sshd connects to, and whether on its loopback.
    to: Option<(Place, bool)>,
    /// Where the request was refused; `None` when the notebook answered.
    refused: Option<Place>,
}

/// The port the notebook listens on, and the browser asks for.
const NOTEBOOK_PORT: u16 = 8888;
/// The ports ssh may be told to listen on, on the laptop.
const LOCAL_PORTS: [u16; 2] = [NOTEBOOK_PORT, 9000];

/// A laptop, a login node and a compute node, and one `-L` between them.
#[derive(Clone, Debug)]
pub struct ForwardSim {
    /// The notebook listens on every address of node17, not on its
    /// loopback alone.
    bind_all: bool,
    /// Which of [`LOCAL_PORTS`] ssh listens on.
    lport: usize,
    /// The middle of `-L` is `localhost`, not `node17`.
    localhost: bool,
    dest: Dest,
}

impl ForwardSim {
    /// `bind` is `all` or `loopback`, `target` `node17` or `localhost`,
    /// `dest` `login`, `node` or `jump`, and `lport` 8888 or 9000.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            bind_all: spec.text("bind", "all") != "loopback",
            lport: usize::from(spec.whole("lport", 8888) == 9000),
            localhost: spec.text("target", "node17") == "localhost",
            dest: Dest::ALL
                .into_iter()
                .find(|d| d.key() == spec.text("dest", "login"))
                .unwrap_or(Dest::Login),
        }
    }

    fn local_port(&self) -> u16 {
        LOCAL_PORTS[self.lport]
    }

    fn target(&self) -> &'static str {
        if self.localhost {
            "localhost"
        } else {
            "node17"
        }
    }

    /// The command as it would be typed.
    fn command(&self) -> String {
        let forward = format!("-L {}:{}:{NOTEBOOK_PORT}", self.local_port(), self.target());
        match self.dest {
            Dest::Login => format!("ssh {forward} hpc"),
            Dest::Node => format!("ssh {forward} node17"),
            Dest::Jump => format!("ssh -J hpc {forward} node17"),
        }
    }

    /// Where a request from the laptop's browser to `localhost:8888`
    /// goes.
    fn route(&self) -> Route {
        let knock = format!("browser to the laptop's port {NOTEBOOK_PORT}");
        if self.dest == Dest::Node {
            return Route {
                hops: vec![
                    (
                        "ssh cannot find node17 from outside the cluster: no tunnel".to_owned(),
                        false,
                    ),
                    (format!("{knock}: refused, nothing listens"), false),
                ],
                exit: None,
                to: None,
                refused: Some(Place::Laptop),
            };
        }
        if self.local_port() != NOTEBOOK_PORT {
            return Route {
                hops: vec![(
                    format!("{knock}: refused, ssh is on {}", self.local_port()),
                    false,
                )],
                exit: None,
                to: None,
                refused: Some(Place::Laptop),
            };
        }
        let exit = if self.dest == Dest::Jump {
            Place::Node
        } else {
            Place::Login
        };
        // The name in the middle of -L, as the exit machine reads it.
        let (to, loopback, what) = match (exit, self.localhost) {
            (Place::Node, false) => (Place::Node, false, "its own network address"),
            (_, false) => (Place::Node, false, "the node's address"),
            (_, true) => (exit, true, "its own loopback"),
        };
        let answers = to == Place::Node && (loopback || self.bind_all);
        let last = if answers {
            "the notebook listens there: it answers"
        } else if to == Place::Login {
            "refused: nothing listens on port 8888 of the login node"
        } else {
            "refused: the notebook listens on 127.0.0.1 only"
        };
        Route {
            hops: vec![
                (format!("{knock}: ssh listens there"), true),
                (
                    if exit == Place::Node {
                        "ssh carries it, encrypted, via the login node to node17's sshd"
                    } else {
                        "ssh carries it, encrypted, to the login node's sshd"
                    }
                    .to_owned(),
                    true,
                ),
                (
                    format!(
                        "sshd on {} opens {}:{NOTEBOOK_PORT}: {what}",
                        exit.name(),
                        self.target()
                    ),
                    true,
                ),
                (last.to_owned(), answers),
            ],
            exit: Some(exit),
            to: Some((to, loopback)),
            refused: (!answers).then_some(to),
        }
    }

    /// A machine's box, with its name and what can be said of it.
    fn machine(svg: &mut Svg, x: f64, name: &str, about: &str) {
        svg.rect((x, 26.0, 120.0, 138.0), 8.0, "lf-soft");
        svg.text((x + 60.0, 42.0), "lf-mid lf-small lf-bold", name);
        svg.text((x + 60.0, 56.0), "lf-mid lf-small lf-muted", about);
    }

    /// A program or a port inside a machine: one line, or two.
    fn part(svg: &mut Svg, x: f64, top: bool, class: &str, lines: (&str, &str)) {
        if top {
            svg.rect((x + 6.0, 64.0, 108.0, 34.0), 5.0, class);
            svg.text((x + 60.0, 78.0), "lf-mid lf-small", lines.0);
            svg.text((x + 60.0, 92.0), "lf-mid lf-mono lf-small", lines.1);
        } else {
            svg.rect((x + 6.0, 126.0, 108.0, 26.0), 5.0, class);
            svg.text((x + 60.0, 143.0), "lf-mid lf-mono lf-small", lines.0);
        }
    }
}

impl Figure for ForwardSim {
    fn size(&self) -> (u32, u32) {
        (400, 288)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let route = self.route();
        let (laptop, login, node) = (4.0, 140.0, 276.0);
        svg.text((200.0, 15.0), "lf-mid lf-mono lf-bold", &self.command());
        Self::machine(&mut svg, laptop, "your laptop", "outside");
        Self::machine(&mut svg, login, "login node (hpc)", "open to outside");
        Self::machine(&mut svg, node, "node17", "inside only");
        svg.line((132.0, 26.0), (132.0, 164.0), "lf-line lf-thin lf-dash");
        let tunnel = route.exit.is_some();
        let listening = self.dest != Dest::Node;
        let refused_at = |place: Place| route.refused == Some(place);
        // The laptop: the browser, and ssh's listener if there is one.
        Self::part(
            &mut svg,
            laptop,
            true,
            "lf-box",
            ("browser asks for", "localhost:8888"),
        );
        Self::part(
            &mut svg,
            laptop,
            false,
            if refused_at(Place::Laptop) {
                "lf-fill-bad"
            } else {
                "lf-c2"
            },
            (
                &if listening {
                    format!("ssh -L :{}", self.local_port())
                } else {
                    "ssh: no tunnel".to_owned()
                },
                "",
            ),
        );
        // The login node: its sshd, and a port 8888 nobody serves.
        Self::part(
            &mut svg,
            login,
            true,
            if refused_at(Place::Login) {
                "lf-fill-bad"
            } else {
                "lf-box"
            },
            ("no listener on", "port 8888"),
        );
        Self::part(
            &mut svg,
            login,
            false,
            if tunnel { "lf-c2" } else { "lf-box" },
            ("sshd :22", ""),
        );
        // The node: the notebook, and its sshd.
        Self::part(
            &mut svg,
            node,
            true,
            if refused_at(Place::Node) {
                "lf-fill-bad"
            } else if route.refused.is_none() {
                "lf-fill-good"
            } else {
                "lf-c3"
            },
            (
                "notebook on",
                if self.bind_all {
                    "0.0.0.0:8888"
                } else {
                    "127.0.0.1:8888"
                },
            ),
        );
        Self::part(
            &mut svg,
            node,
            false,
            if route.exit == Some(Place::Node) {
                "lf-c2"
            } else {
                "lf-box"
            },
            ("sshd :22", ""),
        );
        // The browser's knock on the laptop's own port.
        svg.arrow(
            (64.0, 98.0),
            (64.0, 126.0),
            if tunnel { "lf-line" } else { "lf-bad-line" },
        );
        if let (Some(exit), Some((to, _))) = (route.exit, route.to) {
            // The tunnel, then the plain connection out of it.
            svg.arrow((118.0, 139.0), (146.0, 139.0), "lf-accent-line");
            if exit == Place::Node {
                svg.arrow((254.0, 139.0), (282.0, 139.0), "lf-accent-line");
            }
            let last = if route.refused.is_none() {
                "lf-good-line"
            } else {
                "lf-bad-line"
            };
            match (exit, to) {
                (Place::Login, Place::Node) => svg.arrow((236.0, 126.0), (290.0, 98.0), last),
                (Place::Login, _) => svg.arrow((200.0, 126.0), (200.0, 98.0), last),
                _ => svg.arrow((336.0, 126.0), (336.0, 98.0), last),
            };
        }
        svg.text(
            (200.0, 179.0),
            "lf-mid lf-small lf-muted",
            "accent arrows: inside the encrypted ssh connection",
        );
        for (at, (text, ok)) in route.hops.iter().enumerate() {
            svg.text(
                (8.0, 198.0 + 17.0 * at as f64),
                if *ok { "lf-small" } else { "lf-small lf-bad" },
                &format!("{}  {text}", at + 1),
            );
        }
        let (verdict, class) = match route.refused {
            None => ("The notebook answers.".to_owned(), "lf-good"),
            Some(place) => (format!("Refused at {}.", place.name()), "lf-bad"),
        };
        svg.text((200.0, 276.0), &format!("lf-mid lf-big {class}"), &verdict);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            toggle(
                "bind",
                "Notebook listens on every address (0.0.0.0)",
                self.bind_all,
            ),
            pick("lport", "Port on the laptop", &["8888", "9000"], self.lport),
            pick(
                "target",
                "Target, the middle of -L",
                &["node17:8888", "localhost:8888"],
                usize::from(self.localhost),
            ),
            pick(
                "dest",
                "ssh logs in to",
                &["hpc", "node17", "-J hpc node17"],
                Dest::ALL.iter().position(|d| *d == self.dest).unwrap_or(0),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if action.pressed() == Some("bind") {
            self.bind_all = !self.bind_all;
        }
        if let Some(port) = action.picked("lport") {
            self.lport = port.min(LOCAL_PORTS.len() - 1);
        }
        if let Some(target) = action.picked("target") {
            self.localhost = target == 1;
        }
        if let Some(dest) = action.picked("dest") {
            self.dest = Dest::ALL[dest.min(Dest::ALL.len() - 1)];
        }
    }

    fn readout(&self) -> String {
        let route = self.route();
        let listens = if self.bind_all {
            "0.0.0.0:8888"
        } else {
            "127.0.0.1:8888"
        };
        let command = self.command();
        let Some(exit) = route.exit else {
            return if self.dest == Dest::Node {
                format!(
                    "{command} never connects, because node17 cannot be found from outside the cluster: nothing listens on port {NOTEBOOK_PORT} of the laptop and the browser is refused there."
                )
            } else {
                format!(
                    "{command} listens on port {} of the laptop, but the browser asks for port {NOTEBOOK_PORT} and is refused there.",
                    self.local_port()
                )
            };
        };
        let end = match route.refused {
            None => format!("the notebook, which listens on {listens}, answers"),
            Some(Place::Login) => {
                "nothing listens on port 8888 of the login node, so it is refused".to_owned()
            }
            Some(_) => format!(
                "the notebook listens on {listens} only, so a connection to the node's network address is refused"
            ),
        };
        format!(
            "{command}: the browser's request enters the tunnel at port {NOTEBOOK_PORT} of the laptop and comes out of sshd on {}, which connects to {}:{NOTEBOOK_PORT}; {end}.",
            exit.name(),
            self.target()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let route = self.route();
        all_wanted(goal, |key, want| match key {
            "reached" => (want == "1") == route.refused.is_none(),
            "bind" => (want == "all") == self.bind_all,
            "dest" => want == self.dest.key(),
            "target" => want == self.target(),
            "lport" => want.parse() == Ok(self.local_port()),
            _ => false,
        })
    }
}

// A process tree, and a connection that drops.

/// How the training is started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum How {
    /// In the login shell, in the foreground.
    Shell,
    /// `nohup python train.py &`.
    Nohup,
    /// In a shell inside a tmux session.
    Tmux,
}

impl How {
    const ALL: [Self; 3] = [Self::Shell, Self::Nohup, Self::Tmux];

    fn key(self) -> &'static str {
        match self {
            Self::Shell => "shell",
            Self::Nohup => "nohup",
            Self::Tmux => "tmux",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Job {
    NotStarted,
    Running,
    Killed,
}

/// One process of the tree, as it is drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Proc {
    depth: u8,
    name: &'static str,
    note: &'static str,
    class: &'static str,
}

/// The epochs the training would run for, and the last one the figure
/// lets it reach, so that it never finishes by itself.
const EPOCHS: u32 = 90;

/// A remote machine's processes while the connection comes and goes.
#[derive(Clone, Debug)]
pub struct TmuxSim {
    how: How,
    connected: bool,
    job: Job,
    epoch: u32,
    /// A tmux client of yours shows the session.
    attached: bool,
    /// The last drop killed a tmux client.
    hung: bool,
    /// The last drop killed the training.
    struck: bool,
    /// You left the session with Ctrl-b d.
    left: bool,
    /// The job's shell is dead and pid 1 is its parent now.
    orphan: bool,
    drops: usize,
}

impl TmuxSim {
    /// `how` is `shell`, `nohup` or `tmux`.
    pub fn new(spec: &FigureSpec) -> Self {
        Self::fresh(
            How::ALL
                .into_iter()
                .find(|h| h.key() == spec.text("how", "shell"))
                .unwrap_or(How::Shell),
        )
    }

    /// Just logged in; with tmux, `tmux new -s train` has been typed.
    fn fresh(how: How) -> Self {
        Self {
            how,
            connected: true,
            job: Job::NotStarted,
            epoch: 0,
            attached: how == How::Tmux,
            hung: false,
            struck: false,
            left: false,
            orphan: false,
            drops: 0,
        }
    }

    fn can_start(&self) -> bool {
        self.connected && self.job != Job::Running && (self.how != How::Tmux || self.attached)
    }

    /// Time goes by: a running training gets further.
    fn pass(&mut self, epochs: u32) {
        if self.job == Job::Running {
            self.epoch = (self.epoch + epochs).min(EPOCHS - 1);
        }
    }

    /// The connection is lost: sshd closes the terminal, the kernel
    /// hangs up on the login shell, and the shell on its jobs.
    fn drop_link(&mut self) {
        self.pass(1);
        self.connected = false;
        self.drops += 1;
        self.hung = self.attached;
        self.attached = false;
        self.left = false;
        if self.job == Job::Running {
            match self.how {
                How::Shell => {
                    self.job = Job::Killed;
                    self.struck = true;
                }
                How::Nohup => self.orphan = true,
                How::Tmux => {}
            }
        }
    }

    fn connect(&mut self) {
        self.pass(6);
        self.connected = true;
        self.hung = false;
        self.struck = false;
    }

    /// The processes, parents before children.
    fn tree(&self) -> Vec<Proc> {
        let running = self.job == Job::Running;
        let proc = |depth, name, note, class| Proc {
            depth,
            name,
            note,
            class,
        };
        let mut tree = vec![proc(0, "systemd", "pid 1", "lf-box")];
        if self.connected {
            tree.push(proc(1, "sshd", "your connection", "lf-c2"));
            tree.push(proc(2, "bash", "login shell on pts/0", "lf-c2"));
        } else {
            tree.push(proc(1, "sshd", "lost: closes pts/0", "lf-fill-bad"));
            tree.push(proc(2, "bash", "SIGHUP from the kernel", "lf-fill-bad"));
        }
        let job = "python train.py";
        match self.how {
            How::Shell if running => tree.push(proc(3, job, "on pts/0", "lf-fill-good")),
            How::Shell if self.struck => {
                tree.push(proc(3, job, "SIGHUP from bash", "lf-fill-bad"));
            }
            How::Shell => {}
            How::Nohup if running && self.orphan => {
                tree.push(proc(1, job, "ignored SIGHUP, lives on", "lf-fill-good"));
            }
            How::Nohup if running => tree.push(proc(3, job, "ignores SIGHUP", "lf-fill-good")),
            How::Nohup => {}
            How::Tmux => {
                if self.attached {
                    tree.push(proc(3, "tmux", "client, on pts/0", "lf-c2"));
                } else if self.hung {
                    tree.push(proc(3, "tmux", "client: SIGHUP from bash", "lf-fill-bad"));
                }
                tree.push(proc(
                    1,
                    "tmux server",
                    if self.attached {
                        "session train: attached"
                    } else {
                        "session train: detached"
                    },
                    "lf-c4",
                ));
                tree.push(proc(2, "bash", "on pts/1, the server's", "lf-c4"));
                if running {
                    tree.push(proc(3, job, "on pts/1", "lf-fill-good"));
                }
            }
        }
        tree
    }

    /// How the training stands, for the corner of the drawing.
    fn progress(&self) -> (String, &'static str) {
        match self.job {
            Job::NotStarted => ("not started".to_owned(), "lf-muted"),
            Job::Running => (format!("epoch {} of {EPOCHS}", self.epoch), "lf-good"),
            Job::Killed => (format!("killed at {}", self.epoch), "lf-bad"),
        }
    }

    /// The two lines your terminal ends with.
    fn terminal(&self) -> (String, String) {
        let epoch = format!("epoch {} of {EPOCHS}", self.epoch);
        if !self.connected {
            return (
                "client_loop: send disconnect: Broken pipe".to_owned(),
                "(the laptop's terminal: the remote shell is gone)".to_owned(),
            );
        }
        let running = self.job == Job::Running;
        match self.how {
            How::Shell if running => ("$ python train.py".to_owned(), epoch),
            How::Shell if self.job == Job::Killed => (
                "$ pgrep -f train.py".to_owned(),
                "(prints nothing: no such process)".to_owned(),
            ),
            How::Nohup if running && self.orphan => ("$ tail -n 1 nohup.out".to_owned(), epoch),
            How::Nohup if running => (
                "$ nohup python train.py &".to_owned(),
                "nohup: ignoring input and appending output to 'nohup.out'".to_owned(),
            ),
            How::Shell | How::Nohup => (
                "$".to_owned(),
                "(the login shell waits for a command)".to_owned(),
            ),
            How::Tmux if self.attached && running => (epoch, "[train] 0:python*".to_owned()),
            How::Tmux if self.attached => ("$".to_owned(), "[train] 0:bash*".to_owned()),
            How::Tmux if self.left => {
                ("[detached (from session train)]".to_owned(), "$".to_owned())
            }
            How::Tmux => (
                "$ tmux ls".to_owned(),
                "train: 1 windows (created Tue Dec  8 09:14:03 2026)".to_owned(),
            ),
        }
    }
}

impl Figure for TmuxSim {
    fn size(&self) -> (u32, u32) {
        (400, 268)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text((52.0, 13.0), "lf-mid lf-small lf-bold", "your laptop");
        svg.text(
            (253.0, 13.0),
            "lf-mid lf-small lf-bold",
            "the remote machine's processes",
        );
        // The laptop, and the connection to its sshd (the second row).
        svg.rect((4.0, 46.0, 96.0, 26.0), 5.0, "lf-box");
        svg.text(
            (52.0, 63.0),
            "lf-mid lf-mono lf-small",
            if self.connected { "ssh" } else { "ssh: dead" },
        );
        svg.line(
            (100.0, 59.0),
            (120.0, 59.0),
            if self.connected {
                "lf-accent-line"
            } else {
                "lf-bad-line lf-dash"
            },
        );
        svg.text(
            (52.0, 90.0),
            if self.connected {
                "lf-mid lf-small lf-good"
            } else {
                "lf-mid lf-small lf-bad"
            },
            if self.connected {
                "connected"
            } else {
                "connection lost"
            },
        );
        svg.text((52.0, 128.0), "lf-mid lf-small lf-muted", "the training:");
        let (progress, class) = self.progress();
        svg.text(
            (52.0, 144.0),
            &format!("lf-mid lf-small lf-bold {class}"),
            &progress,
        );
        // The tree: each process under its parent, pushed in.
        let tree = self.tree();
        let left = |depth: u8| 110.0 + 10.0 * f64::from(depth);
        let top = |row: usize| 22.0 + 25.0 * row as f64;
        for (row, proc) in tree.iter().enumerate() {
            let (x, y) = (left(proc.depth), top(row));
            if let Some(parent) = tree[..row].iter().rposition(|p| p.depth + 1 == proc.depth) {
                let px = left(tree[parent].depth) + 5.0;
                svg.path(
                    &format!("M{px} {} V{} H{x}", top(parent) + 22.0, y + 11.0),
                    "lf-none lf-line lf-thin",
                );
            }
            svg.rect((x, y, 396.0 - x, 22.0), 4.0, proc.class);
            svg.text((x + 8.0, y + 15.0), "lf-mono lf-small lf-bold", proc.name);
            svg.text((390.0, y + 15.0), "lf-end lf-small", proc.note);
        }
        // What the laptop's terminal shows.
        let (first, second) = self.terminal();
        svg.rect((4.0, 204.0, 392.0, 58.0), 6.0, "lf-soft");
        svg.text((390.0, 217.0), "lf-end lf-small lf-muted", "your terminal");
        svg.text((12.0, 234.0), "lf-mono lf-small", &first);
        svg.text((12.0, 251.0), "lf-mono lf-small", &second);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "how",
                "Run the training",
                &["in the shell", "with nohup", "inside tmux"],
                How::ALL.iter().position(|h| *h == self.how).unwrap_or(0),
            ),
            button(
                "start",
                if self.how == How::Nohup {
                    "nohup python train.py &"
                } else {
                    "python train.py"
                },
                self.can_start(),
            ),
            button(
                "link",
                if self.connected {
                    "The Wi-Fi drops"
                } else {
                    "Connect again"
                },
                true,
            ),
            button(
                "attach",
                if self.attached {
                    "Detach: Ctrl-b d"
                } else {
                    "tmux attach -t train"
                },
                self.how == How::Tmux && self.connected,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(how) = action.picked("how") {
            *self = Self::fresh(How::ALL[how.min(How::ALL.len() - 1)]);
        }
        match action.pressed() {
            Some("start") if self.can_start() => {
                self.job = Job::Running;
                self.epoch = 1;
                self.orphan = false;
            }
            Some("link") if self.connected => self.drop_link(),
            Some("link") => self.connect(),
            Some("attach") if self.how == How::Tmux && self.connected => {
                self.pass(1);
                self.left = self.attached;
                self.attached = !self.attached;
            }
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let at = format!("epoch {} of {EPOCHS}", self.epoch);
        let running = self.job == Job::Running;
        if !self.connected {
            let lost = "The connection dropped: sshd closed the terminal and the kernel sent SIGHUP to the login shell";
            return match self.how {
                How::Shell if self.struck => format!(
                    "{lost}, which passed it on to python train.py, so the training died at epoch {}.",
                    self.epoch
                ),
                How::Nohup if running => format!(
                    "{lost}, but python train.py ignores that signal: it runs on at {at} as a child of pid 1, with no terminal."
                ),
                How::Tmux => format!(
                    "{lost}{}; the tmux server belongs to no connection, so it and what runs under it {}live on, detached.",
                    if self.hung {
                        " and, through it, to the tmux client"
                    } else {
                        ""
                    },
                    if running {
                        format!("(the training, at {at}) ")
                    } else {
                        String::new()
                    }
                ),
                _ => format!("{lost}, which died; nothing else was running."),
            };
        }
        let again = if self.drops == 0 {
            "You are connected".to_owned()
        } else {
            format!(
                "After {} you are connected again",
                counted(self.drops, "drop", "drops")
            )
        };
        match (self.how, self.job) {
            (How::Shell, Job::Running) => format!(
                "{again}: python train.py runs as a child of the login shell, on the terminal of this connection, at {at}."
            ),
            (How::Shell, Job::Killed) => format!(
                "{again}, in a new login shell: the training is gone, killed by SIGHUP at epoch {}.",
                self.epoch
            ),
            (How::Nohup, Job::Running) if self.orphan => format!(
                "{again}: the training runs on at {at}, but it has no terminal, so all you can do is read nohup.out."
            ),
            (How::Nohup, Job::Running) => format!(
                "{again}: python train.py runs in the background with SIGHUP ignored, writing to nohup.out, at {at}."
            ),
            (How::Tmux, job) => format!(
                "{again}: the tmux server holds the session train on a terminal of its own, {}, and {}.",
                if job == Job::Running {
                    format!("with the training at {at}")
                } else {
                    "with a shell and no training yet".to_owned()
                },
                if self.attached {
                    "your tmux client shows it"
                } else {
                    "no client is attached"
                }
            ),
            _ => format!(
                "{again} and no training runs: the login shell is on pts/0, the terminal sshd made for this connection."
            ),
        }
    }

    fn reached(&self, goal: &str) -> bool {
        let job = match self.job {
            Job::NotStarted => "none",
            Job::Running => "running",
            Job::Killed => "killed",
        };
        all_wanted(goal, |key, want| match key {
            "job" => want == job,
            "how" => want == self.how.key(),
            "dropped" => (want == "1") == (self.drops > 0),
            "drops" => want.parse() == Ok(self.drops),
            "connected" => (want == "1") == self.connected,
            "attached" => (want == "1") == self.attached,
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

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    /// The texts of a drawing that would run over its edges, by a rough
    /// measure of each font: wide enough to catch a line that is too long.
    fn overflowing(figure: &dyn Figure) -> Vec<String> {
        let (width, _) = figure.size();
        let drawing = figure.draw();
        let mut out = Vec::new();
        for piece in drawing.split("<text ").skip(1) {
            let attr = |name: &str| {
                let from = piece.find(&format!("{name}=\""))? + name.len() + 2;
                Some(&piece[from..from + piece[from..].find('"')?])
            };
            let x: f64 = attr("x").and_then(|x| x.parse().ok()).expect("an x");
            let class = attr("class").expect("a class");
            let from = piece.find('>').expect("a text") + 1;
            let text = &piece[from..from + piece[from..].find("</text>").expect("an end")];
            let text = text
                .replace("&amp;", "&")
                .replace("&lt;", "<")
                .replace("&gt;", ">")
                .replace("&quot;", "\"");
            let size = if class.contains("lf-digit") {
                20.0
            } else if class.contains("lf-big") {
                17.0
            } else if class.contains("lf-small") {
                11.0
            } else if class.contains("lf-tiny") {
                9.5
            } else {
                13.0
            };
            let per = if class.contains("lf-mono") {
                0.61
            } else if class.contains("lf-bold") || class.contains("lf-big") {
                0.58
            } else {
                0.54
            };
            let long = text.chars().count() as f64 * size * per;
            let (from, to) = if class.contains("lf-mid") {
                (x - long / 2.0, x + long / 2.0)
            } else if class.contains("lf-end") {
                (x - long, x)
            } else {
                (x, x + long)
            };
            if from < 0.0 || to > f64::from(width) {
                out.push(format!("{text} ({from:.0} to {to:.0})"));
            }
        }
        out
    }

    fn number_of(lesson: &Lesson, key: &str) -> f64 {
        let id = format!("{}.{key}", lesson.id);
        match lesson.questions().find(|q| q.id == id).map(|q| &q.answer) {
            Some(Answer::Number { value, .. }) => *value,
            other => panic!("{key} is not a number: {other:?}"),
        }
    }

    #[test]
    fn the_lesson_has_its_shape() {
        let lesson = remote();
        assert_eq!(lesson.id, "linux.remote");
        assert!(
            (18..=24).contains(&lesson.steps.len()),
            "{}",
            lesson.steps.len()
        );
        assert_eq!(lesson.questions().count(), 10);
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        assert!(goals >= 2);
        let mut text_run = 0;
        let mut figures = std::collections::BTreeSet::new();
        for step in &lesson.steps {
            match step {
                Step::Text { body } => {
                    text_run += 1;
                    assert!(text_run <= 2, "three texts in a row");
                    assert!(!body.contains('\u{2014}'), "an em dash");
                }
                Step::Figure { figure: spec, .. } => {
                    text_run = 0;
                    assert!(spec.id.starts_with("ssh-"));
                    figures.insert(spec.id.clone());
                }
                _ => text_run = 0,
            }
        }
        assert_eq!(figures.len(), 4);
        assert!(matches!(
            lesson.steps.last(),
            Some(Step::Text { body }) if body.starts_with("**What you can do now**")
        ));
    }

    #[test]
    fn the_sums_are_right() {
        let lesson = remote();
        // 50 GB over 100 Mbit/s: 4 000 s; over 1 Gbit/s of fibre: 400 s.
        assert!((transfer_seconds(DATASET, UPLINK) - 4000.0).abs() < 1e-9);
        assert!((transfer_seconds(DATASET, 1e9) - 400.0).abs() < 1e-9);
        assert!((number_of(&lesson, "uplink") - 4000.0 / 60.0).abs() < 1e-9);
        assert!((UPLINK / 8.0 - 12.5e6).abs() < 1e-9);
        // 300 000 round trips of 10 ms: 3 000 s, for 1.2 GB of data that
        // the line carries in about 100 s.
        assert!((SMALL_FILES * ROUND_TRIP - 3000.0).abs() < 1e-9);
        assert!((number_of(&lesson, "smallfiles") - 50.0).abs() < 1e-9);
        let data = SMALL_FILES * 4096.0;
        assert!((data / 1e9 - 1.2288).abs() < 1e-9);
        assert!((transfer_seconds(data, UPLINK) - 98.304).abs() < 1e-6);
        // rw------- is 600, and three missed keepalives of 60 s are 180 s.
        assert_eq!(
            number_of(&lesson, "mode"),
            f64::from(mode_digits("rw-------"))
        );
        assert_eq!(mode_digits("rw-r--r--"), 644);
        assert_eq!(mode_digits("rwx------"), 700);
        let (interval, tries) = (60, 3);
        let said = lesson.steps.iter().any(|step| {
            matches!(step, Step::Text { body }
                if body.contains(&format!("`ServerAliveInterval {interval}`"))
                    && body.contains(&format!("{} s, ssh gives up", interval * tries)))
        });
        assert!(said, "the keepalive sum is not in the text");
        // The explanations quote the same numbers.
        let explain = |key: &str| {
            let id = format!("linux.remote.{key}");
            lesson
                .questions()
                .find(|q| q.id == id)
                .map(|q| q.explain.clone())
                .expect("a question")
        };
        for quoted in [
            "12.5 MB/s",
            "4 000 s",
            "about 67 minutes",
            "400 s",
            "125 MB/s",
        ] {
            assert!(explain("uplink").contains(quoted), "{quoted}");
        }
        for quoted in ["3 000 s", "50 minutes", "1.2 GB", "about 100 seconds"] {
            assert!(explain("smallfiles").contains(quoted), "{quoted}");
        }
    }

    /// The octal digits of a mode written as `ls -l` shows it, read as a
    /// decimal number: "rw-r--r--" gives 644.
    fn mode_digits(shown: &str) -> u32 {
        shown.as_bytes().chunks(3).fold(0, |all, who| {
            let digit = who
                .iter()
                .zip([4, 2, 1])
                .filter(|(letter, _)| **letter != b'-')
                .map(|(_, worth)| worth)
                .sum::<u32>();
            all * 10 + digit
        })
    }

    #[test]
    fn the_flag_is_taken_in_its_forms() {
        let lesson = remote();
        let Some(Answer::Word { accepted }) = lesson
            .questions()
            .find(|q| q.id == "linux.remote.lflag")
            .map(|q| q.answer.clone())
        else {
            panic!("no word question");
        };
        let answer = Answer::Word { accepted };
        for typed in [
            "-L 16006:gpu03:6006",
            "-L16006:gpu03:6006",
            "ssh -L 16006:gpu03:6006 hpc",
        ] {
            assert_eq!(
                answer.check(&learn_types::Given::Text(typed.to_owned())),
                Ok(true),
                "{typed}"
            );
        }
        for typed in ["-L 6006:gpu03:16006", "-L 16006:localhost:6006"] {
            assert_eq!(
                answer.check(&learn_types::Given::Text(typed.to_owned())),
                Ok(false),
                "{typed}"
            );
        }
    }

    #[test]
    fn a_key_login_goes_through_five_messages() {
        let mut a = AuthSim::new(&fig("ssh-auth"));
        assert!(a.reached("login=none&pub=1&known=1"));
        for _ in 0..4 {
            a.act(&press("step"));
            assert!(a.reached("login=none"), "{}", a.readout());
        }
        a.act(&press("step"));
        assert!(a.reached("login=shell"), "{}", a.readout());
        assert!(a.readout().contains("succeeded"));
        let drawing = a.draw();
        for part in [
            "authorized_keys",
            "known_hosts",
            "id_ed25519.pub",
            "ssh_host_ed25519_key",
            "data-hit=\"steal:private\"",
            "Logged in",
        ] {
            assert!(drawing.contains(part), "{part}");
        }
        a.act(&press("step"));
        assert!(a.reached("login=none"));
    }

    #[test]
    fn a_missing_public_key_means_a_password() {
        // The goal of the lesson: a server never seen, without the key.
        let spec = fig("ssh-auth").set("pub", 0).set("known", "no");
        let mut a = AuthSim::new(&spec);
        assert!(!a.reached("login=shell"));
        a.act(&press("step"));
        a.act(&press("step"));
        assert!(a.reached("login=asking&known=0"), "{}", a.readout());
        assert!(a.controls().contains(&button("step", "Answer yes", true)));
        a.act(&press("step"));
        assert!(a.reached("login=none&known=1"));
        a.act(&press("step"));
        assert!(a.reached("login=password"), "{}", a.readout());
        assert!(a.draw().contains("key refused"));
        a.act(&press("pub"));
        assert!(a.reached("login=none&pub=1"));
        for _ in 0..5 {
            a.act(&press("step"));
        }
        assert!(a.reached("login=shell"), "{}", a.readout());
    }

    #[test]
    fn a_new_host_key_stops_the_login() {
        let mut a = AuthSim::new(&fig("ssh-auth"));
        a.act(&press("host"));
        a.act(&press("step"));
        a.act(&press("step"));
        assert!(a.reached("login=warning&known=0"), "{}", a.readout());
        assert!(a.draw().contains("REMOTE HOST IDENTIFICATION HAS CHANGED"));
        assert!(
            a.readout()
                .contains("showed host key B, but known_hosts holds A")
        );
        // ssh-keygen -R server, then the first-time question again.
        assert!(
            a.controls()
                .contains(&button("step", "ssh-keygen -R server", true))
        );
        a.act(&press("step"));
        a.act(&press("step"));
        a.act(&press("step"));
        assert!(a.reached("login=asking"));
        for _ in 0..3 {
            a.act(&press("step"));
        }
        assert!(a.reached("login=shell&known=1"), "{}", a.readout());
        // The old key back on the server is a change again.
        a.act(&press("host"));
        a.act(&press("step"));
        a.act(&press("step"));
        assert!(a.reached("login=warning"));
    }

    #[test]
    fn only_a_bare_private_key_lets_an_attacker_in() {
        let mut a = AuthSim::new(&fig("ssh-auth"));
        for file in ["public", "known", "host", "authorized"] {
            a.act(&hit(&format!("steal:{file}")));
            assert!(a.reached(&format!("stolen={file}&attacker=0")), "{file}");
            assert!(a.draw().contains("copied"));
        }
        assert!(a.readout().contains("public keys and nothing else"));
        a.act(&hit("steal:private"));
        assert!(a.reached("stolen=private&attacker=1"), "{}", a.readout());
        a.act(&press("pass"));
        assert!(a.reached("attacker=0&pass=1"));
        assert!(a.readout().contains("guesses the passphrase"));
        a.act(&press("pass"));
        a.act(&press("pub"));
        assert!(a.reached("attacker=0"), "no server trusts the key");
        a.act(&hit("steal:private"));
        assert!(a.reached("stolen=none"));
        let started = AuthSim::new(&fig("ssh-auth").set("steal", "host").set("pass", 1));
        assert!(started.reached("stolen=host&pass=1"));
        assert!(started.readout().contains("pose as the server"));
    }

    #[test]
    fn the_config_is_read_as_ssh_reads_it() {
        // What `ssh -G` printed for this file on OpenSSH 10.2.
        let c = ConfigSim::new(&fig("ssh-config"));
        let hpc = c.resolve("hpc");
        assert_eq!(hpc.hostname, "login.cluster.example");
        assert_eq!(hpc.user, "sdevries");
        assert_eq!(hpc.identity.as_deref(), Some("~/.ssh/id_ed25519_hpc"));
        assert_eq!(hpc.jump, None);
        assert!(hpc.shared && hpc.persist.as_deref() == Some("10m"));
        let node = c.resolve("node17");
        assert_eq!(node.hostname, "node17");
        assert_eq!(node.user, "sdevries");
        assert_eq!(node.jump.as_deref(), Some("hpc"));
        assert_eq!(node.alive.as_deref(), Some("60"));
        let gpu = c.resolve("gpu03");
        assert_eq!((gpu.user.as_str(), gpu.identity), ("sanne", None));
        assert_eq!(gpu.jump, None);
        assert!(gpu.shared);
        assert_eq!(c.fate("hpc"), Fate::Connects);
        assert_eq!(c.fate("node17"), Fate::Connects);
        assert_eq!(c.fate("gpu03"), Fate::NoName("gpu03".to_owned()));
        assert!(matches("node*", "node17") && !matches("node*", "gpu03"));
        assert!(matches("*", "anything") && !matches("hpc", "hpc2"));
        assert!(matches("*.example", "a.example") && !matches("a*b", "ab2"));
    }

    #[test]
    fn a_config_line_switched_off_breaks_what_it_served() {
        let mut c = ConfigSim::new(&fig("ssh-config"));
        assert!(c.reached("cmd=hpc&works=1&jump=0&shared=1"));
        assert!(
            c.readout()
                .contains("ssh -i ~/.ssh/id_ed25519_hpc sdevries@login.cluster.example")
        );
        // HostName off: the laptop looks for a machine called hpc.
        c.act(&hit("line:1"));
        assert!(c.reached("works=0"));
        assert!(c.draw().contains("cannot find a machine called hpc"));
        c.act(&press("all"));
        // IdentityFile off: the default keys are not the cluster's.
        c.act(&hit("line:6"));
        assert!(c.reached("works=0"), "{}", c.readout());
        assert!(c.readout().contains("the wrong key was offered"));
        assert!(c.draw().contains("It fails."));
        c.act(&hit("line:6"));
        // ControlPath off: nothing to share a connection through.
        c.act(&hit("line:10"));
        assert!(c.reached("works=1&shared=0"));
        assert!(c.draw().contains("a new login every time"));
        c.act(&hit("line:10"));
        c.act(&hit("line:11"));
        assert!(c.draw().contains("shared while a session is open"));
        // A Host line cannot be switched off.
        c.act(&hit("line:0"));
        c.act(&hit("line:99"));
        c.act(&press("all"));
        assert!(c.reached("works=1&shared=1"));
        c.act(&choose("cmd", 2));
        assert!(c.reached("cmd=gpu03&works=0&user=sanne"));
        let drawing = c.draw();
        assert!(
            drawing.contains("data-hit=\"line:3\"") && !drawing.contains("data-hit=\"line:0\"")
        );
        assert!(drawing.contains("applies to gpu03"));
    }

    #[test]
    fn the_jump_and_the_user_bring_node17_in_reach() {
        let spec = fig("ssh-config")
            .set("cmd", "node17")
            .set("off", "proxyjump,user");
        let mut c = ConfigSim::new(&spec);
        assert!(c.reached("cmd=node17&works=0&jump=0&user=sanne"));
        assert!(c.readout().contains("cannot find a machine called node17"));
        assert!(c.draw().contains("# ProxyJump hpc"));
        // The jump alone: both logins are made under the laptop's name.
        c.act(&hit("line:3"));
        assert!(c.reached("works=0&jump=1"));
        assert!(
            c.readout()
                .contains("sanne@login.cluster.example: Permission denied"),
            "{}",
            c.readout()
        );
        c.act(&hit("line:5"));
        assert!(c.reached("cmd=node17&works=1"), "{}", c.readout());
        assert!(c.draw().contains("sdevries@login.cluster.example"));
        assert!(
            c.readout()
                .contains("through sdevries@login.cluster.example")
        );
    }

    #[test]
    fn a_forward_ends_where_its_middle_is_looked_up() {
        // Every setting, against the rule worked out by hand.
        for bind_all in [true, false] {
            for (lport, port) in LOCAL_PORTS.iter().enumerate() {
                for localhost in [false, true] {
                    for dest in Dest::ALL {
                        let f = ForwardSim {
                            bind_all,
                            lport,
                            localhost,
                            dest,
                        };
                        let answers = *port == NOTEBOOK_PORT
                            && match (dest, localhost) {
                                (Dest::Node, _) | (Dest::Login, true) => false,
                                (Dest::Jump, true) => true,
                                (Dest::Login | Dest::Jump, false) => bind_all,
                            };
                        assert_eq!(f.reached("reached=1"), answers, "{}", f.readout());
                        assert_eq!(f.route().refused.is_none(), answers);
                        assert!(f.draw().contains(&f.command()));
                        assert!(overflowing(&f).is_empty(), "{:?}", overflowing(&f));
                    }
                }
            }
        }
    }

    #[test]
    fn a_forward_is_refused_at_the_right_machine() {
        // The figure of the lesson: localhost is the login node's own.
        let mut f = ForwardSim::new(&fig("ssh-forward").set("target", "localhost"));
        assert_eq!(f.command(), "ssh -L 8888:localhost:8888 hpc");
        assert_eq!(f.route().refused, Some(Place::Login));
        assert!(f.draw().contains("Refused at the login node."));
        f.act(&choose("target", 0));
        assert!(f.reached("reached=1&target=node17&dest=login"));
        assert!(f.draw().contains("The notebook answers."));
        // Another port on the laptop: the browser knocks at the wrong one.
        f.act(&choose("lport", 1));
        assert_eq!(f.command(), "ssh -L 9000:node17:8888 hpc");
        assert_eq!(f.route().refused, Some(Place::Laptop));
        assert!(f.reached("reached=0&lport=9000"));
        f.act(&choose("lport", 0));
        // node17 has no name outside.
        f.act(&choose("dest", 1));
        assert_eq!(f.route().refused, Some(Place::Laptop));
        assert!(f.readout().contains("never connects"));
        // On loopback, a connection to the node's address is refused.
        f.act(&choose("dest", 0));
        f.act(&press("bind"));
        assert_eq!(f.route().refused, Some(Place::Node));
        assert!(f.readout().contains("127.0.0.1:8888 only"));
    }

    #[test]
    fn a_loopback_notebook_is_reached_from_its_own_node() {
        let mut f = ForwardSim::new(&fig("ssh-forward").set("bind", "loopback"));
        let goal = "reached=1&bind=loopback";
        assert!(!f.reached(goal));
        f.act(&choose("dest", 2));
        assert!(!f.reached(goal), "node17 is its network address");
        f.act(&choose("target", 1));
        assert!(f.reached(goal), "{}", f.readout());
        assert_eq!(f.command(), "ssh -J hpc -L 8888:localhost:8888 node17");
        assert_eq!(f.route().exit, Some(Place::Node));
        assert_eq!(f.route().to, Some((Place::Node, true)));
        // Opening the notebook to the cluster is not the answer asked for.
        f.act(&press("bind"));
        assert!(f.reached("reached=1") && !f.reached(goal));
    }

    #[test]
    fn a_dropped_connection_hangs_up_on_the_shell_and_its_job() {
        let mut t = TmuxSim::new(&fig("ssh-tmux"));
        assert!(t.reached("job=none&connected=1&dropped=0&attached=0"));
        t.act(&press("attach"));
        assert!(t.reached("attached=0"), "no tmux here");
        t.act(&press("start"));
        assert!(t.reached("job=running"));
        assert!(t.draw().contains("python train.py"));
        t.act(&press("link"));
        assert!(t.reached("job=killed&connected=0&drops=1"));
        let drawing = t.draw();
        assert!(drawing.contains("SIGHUP from the kernel") && drawing.contains("SIGHUP from bash"));
        assert!(t.readout().contains("the training died at epoch 2"));
        t.act(&press("start"));
        assert!(
            t.reached("job=killed"),
            "nothing starts without a connection"
        );
        t.act(&press("link"));
        assert!(t.reached("job=killed&connected=1"));
        assert!(t.draw().contains("pgrep -f train.py"));
        assert!(!t.draw().contains("SIGHUP from bash"));
    }

    #[test]
    fn nohup_keeps_the_job_but_not_its_terminal() {
        let mut t = TmuxSim::new(&fig("ssh-tmux").set("how", "nohup"));
        t.act(&press("start"));
        assert!(t.draw().contains("nohup: ignoring input"));
        t.act(&press("link"));
        assert!(t.reached("job=running&connected=0"));
        // The job hangs under pid 1 now.
        let orphan = t
            .tree()
            .into_iter()
            .find(|p| p.name == "python train.py")
            .expect("the job");
        assert_eq!(orphan.depth, 1);
        t.act(&press("link"));
        assert!(t.reached("job=running&dropped=1&attached=0"));
        assert!(t.draw().contains("tail -n 1 nohup.out"));
        assert!(t.readout().contains("no terminal"));
    }

    #[test]
    fn a_tmux_session_outlives_the_connection() {
        // The goal of the lesson, from the figure as it starts.
        let mut t = TmuxSim::new(&fig("ssh-tmux"));
        let goal = "job=running&dropped=1&attached=1";
        assert!(!t.reached(goal));
        t.act(&choose("how", 2));
        assert!(t.reached("how=tmux&attached=1&job=none"));
        t.act(&press("start"));
        assert!(!t.reached(goal));
        t.act(&press("link"));
        assert!(t.reached("job=running&attached=0&connected=0"));
        let drawing = t.draw();
        assert!(drawing.contains("client: SIGHUP from bash"));
        assert!(drawing.contains("session train: detached"));
        t.act(&press("attach"));
        assert!(t.reached("attached=0"), "no attaching while offline");
        t.act(&press("link"));
        assert!(t.draw().contains("tmux ls"));
        assert!(!t.reached(goal));
        t.act(&press("attach"));
        assert!(t.reached(goal), "{}", t.readout());
        assert!(t.readout().contains("After 1 drop"));
        // The training went on while nobody watched.
        assert!(t.epoch > 5);
        t.act(&press("attach"));
        assert!(t.draw().contains("[detached (from session train)]"));
        assert!(t.reached("job=running&attached=0"));
        // It never runs out by itself.
        for _ in 0..80 {
            t.act(&press("link"));
        }
        assert!(t.reached("job=running") && t.epoch < EPOCHS);
    }

    #[test]
    fn the_drawings_keep_inside_their_edges() {
        let mut figures: Vec<Box<dyn Figure>> = Vec::new();
        for spec in [
            fig("ssh-auth"),
            fig("ssh-auth")
                .set("pub", 0)
                .set("known", "no")
                .set("pass", 1),
            fig("ssh-auth").set("host", 1).set("steal", "private"),
            fig("ssh-config"),
            fig("ssh-config")
                .set("cmd", "node17")
                .set("off", "proxyjump,user"),
            fig("ssh-config")
                .set("cmd", "gpu03")
                .set("off", "controlpersist"),
            fig("ssh-config").set("off", "identityfile,controlpath,serveraliveinterval"),
            fig("ssh-tmux"),
            fig("ssh-tmux").set("how", "nohup"),
            fig("ssh-tmux").set("how", "tmux"),
        ] {
            figures.push(figure(&spec).expect("a figure"));
        }
        for drawn in &mut figures {
            // As it starts, and after each of a run of presses.
            for step in 0..16 {
                let (width, height) = drawn.size();
                assert!(width <= 400 && height <= 340);
                assert!(
                    overflowing(drawn.as_ref()).is_empty(),
                    "{:?}",
                    overflowing(drawn.as_ref())
                );
                assert!(drawn.readout().ends_with('.'), "{}", drawn.readout());
                drawn.act(&press("step"));
                drawn.act(&press(
                    ["start", "link", "link", "attach", "attach"][step % 5],
                ));
                if step == 9 {
                    for file in KeyFile::ALL {
                        drawn.act(&hit(&format!("steal:{}", file.key())));
                        assert!(overflowing(drawn.as_ref()).is_empty());
                    }
                }
            }
        }
    }
}
