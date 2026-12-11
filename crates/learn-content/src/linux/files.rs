//! Lesson 2: files, permissions and what an inode is.
//!
//! Its figures: nine permission bits to press, a filesystem small enough
//! to see whole, a path resolved one component at a time, and a umask
//! clearing bits.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, bytes, counted, pick};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![files()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "fs-perms" => Box::new(Perms::new(spec)),
        "fs-inodes" => Box::new(TinyFs::new(spec)),
        "fs-path" => Box::new(PathWalk::new(spec)),
        "fs-umask" => Box::new(Umask::new(spec)),
        _ => return None,
    })
}

fn files() -> Lesson {
    Lesson::new("linux", "files", "Names, inodes and permissions", 22)
        .summary("Explain a full disk that du cannot account for, or a Permission denied, from what a name, an inode and a mode are, and predict what ln, rm, chmod and umask will do.")
        .text(
            r"You have always found files by name. The kernel does not keep them by name. To the kernel a file is a numbered record, an **inode**, and a name is only a pointer to one. A disk that is full of nothing, a file you may write but cannot delete, a `Permission denied` on a file whose mode says you may read it: each comes from mixing the two up.

A file is three things, kept in three places:

- its **data blocks**: the bytes themselves, in blocks of 4 KiB on a usual Linux filesystem;
- its **inode**: everything about the file except its name. The type (regular file, directory, symbolic link), the permission bits, the owner and group, the size, the timestamps, a **link count**, and the list of where its data blocks are;
- its **names**: each one an entry in some directory.

`stat` prints an inode:

```
$ printf 'hello\n' > notes.txt
$ stat notes.txt
  File: notes.txt
  Size: 6               Blocks: 8          IO Block: 4096   regular file
Device: 8,1     Inode: 1068199     Links: 1
Access: (0644/-rw-r--r--)  Uid: ( 1002/     dev)   Gid: ( 1002/     dev)
Access: 2026-12-08 18:01:03.971868254 +0000
Modify: 2026-12-08 18:01:03.971868254 +0000
Change: 2026-12-08 18:01:03.971868254 +0000
 Birth: 2026-12-08 18:01:03.971868254 +0000
```

`Modify` is the last change to the data, `Change` the last change to the inode itself, such as a `chmod` or a new name. `Blocks` counts units of 512 bytes, whatever the real block size: 8 × 512 = 4 096 bytes, one block, for 6 bytes of data.

(On your Mac `stat` is a different program with other options; `stat -x` prints much the same.)",
        )
        .text(
            "A **directory** is a file too. Its data is a table of entries, each a name and an inode number, and nothing else: the size, owner and mode that `ls -l` prints are read from each file's inode. A name pointing at an inode is called a **hard link**.

The kernel resolves a path one component at a time. For `/data/team/run1/model.pt` it starts at the inode of `/` (number 2 on ext4), looks up `data` in that directory's table, goes to the inode it names, looks up `team` there, and so on. A path with no leading `/` starts at the process's current directory.

One inode can have several names. `ln` adds a hard link, and `ln -s` makes a **symbolic link**:

```
$ ln notes.txt same.txt
$ ln -s notes.txt short.txt
$ ls -li
total 8
1068199 -rw-r--r-- 2 dev dev 6 Dec  8 18:01 notes.txt
1068199 -rw-r--r-- 2 dev dev 6 Dec  8 18:01 same.txt
1068200 lrwxrwxrwx 1 dev dev 9 Dec  8 18:01 short.txt -> notes.txt
```

The first column is the inode number, the third the link count. `notes.txt` and `same.txt` are one inode with two names. Neither is the original: write through one and you read it through the other, and `chmod` on one changes both, because the mode lives in the inode.

`short.txt` is another kind of thing: a new inode of type `l` whose content is a path, here the 9 characters `notes.txt`. When the kernel meets one while resolving a path, it reads that path and carries on from there. `readlink short.txt` prints it.

- A hard link must be in the same filesystem as its inode, and may not point at a directory. A symbolic link can point anywhere, at anything.
- A symbolic link is only a path. Remove `notes.txt` and `cat short.txt` says `No such file or directory`: the link **dangles**. `same.txt` still reads `hello`.
- The link count counts hard links only. A new directory starts at 2, its name in its parent and its own `.` entry, and gains one for the `..` of each subdirectory.",
        )
        .number(
            "dirlinks",
            "You run this in an empty directory:

```bash
mkdir proj
mkdir proj/a proj/b
touch proj/f
ln proj/f proj/g
ln -s f proj/h
```

What link count does `ls -ld proj` show?",
            4.0,
            "",
            "A directory starts at 2: the name `proj` in its parent, and its own `.` entry. Each subdirectory holds a `..` that points back at it, so `a` and `b` add one each: 4. Files and symbolic links inside add nothing, because they hold no entry that points at `proj`.

The other counts: `f` and `g` are one inode with 2 links, and `h` is an inode of its own with 1 link, holding the one-character path `f`. (This is how ext4 and XFS count. Btrfs shows 1 for every directory.)",
        )
        .hint("A new directory has 2. What points back at `proj` from inside `a` and from inside `b`?")
        .text(
            r"There is no system call that deletes a file. `rm` calls `unlink`, which removes one **name** and takes one off the inode's link count. The kernel frees the inode and its blocks only when both of these hold:

- the link count is 0;
- no process has the file open.

The second condition is why a package update can replace a library while programs are running it: they keep the old inode until they exit. It also sets a classic trap. A service writes to `app.log`. The disk fills up, someone runs `rm app.log`, and nothing is freed, because the service still has the file open and goes on writing to an inode that has no name.

- `df` asks the filesystem how many blocks are in use. It says the disk is full.
- `du` walks the directories and adds up the files it can reach by name. It finds nothing big.

Here it is with a 20 MiB file, in a scratch directory on the disk. `exec 3< app.log` makes the shell itself open the file, as descriptor 3, and keep it open:

```
$ head -c 20M /dev/zero > app.log
$ exec 3< app.log
$ du -sh .
21M     .
$ rm app.log
$ du -sh .
4.0K    .
$ ls -l /proc/$$/fd | grep deleted
lr-x------ 1 dev dev 64 Dec  8 18:09 3 -> /home/dev/scratch/app.log (deleted)
```

`/proc/<pid>/fd` lists what a process has open (`$$` is the shell's own pid), and the kernel marks a file that has lost its last name. To search every process at once, `sudo lsof +L1` lists the open files whose link count is below 1.

To get the space back, make the process close the file: restart the service, or tell it to reopen its logs, which is what log rotation does. If it must keep running, empty the file through the kernel's handle on it, with the pid and the descriptor from the listing:

```bash
: > /proc/4242/fd/3
```

(macOS has no `/proc`; there `lsof` is the way in.)",
        )
        .figure(
            fig("fs-inodes"),
            "A filesystem small enough to see whole: one directory, 6 inodes, 12 blocks and one process. Press a name to choose it. Give it a hard link and a symbolic link, remove names, and watch the link counts and the free space.",
        )
        .goal(
            "freed",
            "Process 811, a service, has `app.log` open. Remove the name `app.log` and read what `df` and `du` say now. Then get its 4 blocks back.",
            fig("fs-inodes").set("open", 1),
            "free_min=8&orphans=0",
            "After `rm` the inode has no name and is still open, so nothing is freed: `df` goes on counting 8 of 12 blocks, while `du` finds only the 4 that a name leads to. Closing the file is what frees it, here as on a real machine: when the last descriptor goes, the kernel sees a link count of 0 and nobody using the file, and releases the inode and its 4 blocks.

Had `app.log` had a second hard link, `rm app.log` would have freed nothing for a different reason: the inode would still have a name.",
        )
        .hint("Choose `app.log`, press rm, then make the process close the file.")
        .text(
            "So `df` and `du` answer different questions. `df` reports the filesystem's own counters. `du` adds up what it can reach by name from where you point it. When they disagree, something is using blocks that no name under that directory leads to.

Both count **blocks**, not bytes. A filesystem hands out space a whole block at a time, 4 KiB on ext4 and XFS, so the last block of a file is usually part empty:

```
$ printf x > one.txt
$ ls -l one.txt
-rw-r--r-- 1 dev dev 1 Dec  8 18:09 one.txt
$ du -h one.txt
4.0K    one.txt
$ du -h --apparent-size one.txt
1       one.txt
```

One byte of data takes 4 KiB of disk. `ls -l` shows the size in the inode; `du` shows the blocks.

Every file also needs an inode, and those can run out by themselves. ext4 makes all its inodes when the filesystem is created, by default one for every 16 KiB of space, and never adds more. `df -i` counts them:

```
$ df -i /
Filesystem      Inodes  IUsed   IFree IUse% Mounted on
/dev/sda1      6422528 239350 6183178    4% /
```

(This 48 GB disk has one inode for about every 8 KiB: the ratio is whatever was chosen when the filesystem was made.) When `IFree` is 0, creating a file fails with `No space left on device`, however many gigabytes `df -h` shows free. XFS makes inodes as it needs them, but a shared cluster usually puts a quota on the number of files you may have, and that runs out the same way.

This is what goes wrong with a dataset of ten million small files: each wastes the tail of a block, each takes an inode, and each `open` is a walk through directories for a few kilobytes of data. It is why training data is packed into **shards**. WebDataset keeps the samples in ordinary tar files, and Parquet keeps many rows in one file: a few thousand large files in place of ten million small ones.",
        )
        .about(
            "tinyfiles",
            "A dataset is 10 000 000 files of 1 000 bytes each, on a filesystem with 4 KiB blocks. How many gigabytes of disk do the files take? (1 GB = 10⁹ bytes. Count data blocks only.)",
            40.96,
            1.0,
            "GB",
            "Each file takes one whole block: 10 000 000 × 4 096 bytes = 40.96 GB, for 10 GB of data. Three quarters of the space is empty block tails.

The files also take 10 000 000 inodes. An ext4 filesystem of 100 GB made with the default of one inode per 16 KiB has 100 × 10⁹ ÷ 16 384 ≈ 6.1 million of them, so this dataset does not fit on it at all, though it needs only 41 of the 100 GB. Packed into tar shards of 1 GB it would take sixteen inodes and about 15 GB: tar spends a 512-byte header on each file and rounds its data up to a multiple of 512 bytes, so a file of 1 000 bytes takes 1 536.",
        )
        .hint("A file of 1 000 bytes still takes a whole block of 4 096 bytes.")
        .goal(
            "noinodes",
            "This filesystem has 6 inodes, and 3 are in use. Use up the rest while blocks are still free, then ask for one more symbolic link.",
            fig("fs-inodes"),
            "inodes_free=0&refused=1",
            "Each symbolic link took an inode and no block, because a short path is stored inside the inode itself. After three of them every inode is taken while 4 of the 12 blocks are free, and the next `ln -s` fails with `No space left on device`: the message is about inodes, not bytes.

Press `ln` now: a hard link still works, since it is only one more entry in the directory, pointing at an inode that already exists. On a real machine the cure is the same as for bytes: find the directory with millions of entries (`du --inodes` counts them) and delete or pack them.",
        )
        .hint("Which button makes a new inode without using a block?")
        .text(
            "Now the part of the inode that decides who may do what. Every inode has an owner (a user id), a group (a group id) and a **mode**. The mode you see in `ls -l` is nine bits: read, write and execute, three times over. One triple is for the **user** who owns the file, one for members of its **group**, one for everyone else, called **other**. A line of `ls -l` might read:

```
-rw-r-----  1 sanne ml  1204 Dec  8 18:09 results.csv
```

The first character is the type: `-` a regular file, `d` a directory, `l` a symbolic link. Then `rw-` for the user sanne, `r--` for the group ml, `---` for other.

Three bits are one octal digit, with r = 4, w = 2 and x = 1. So `rw-` is 6, `r--` is 4, `---` is 0: the mode is 640, and `chmod 640 results.csv` sets it. Likewise 755 is `rwxr-xr-x` and 600 is `rw-------`.

When a process asks for a file, the kernel picks **one** triple and looks at nothing else:

1. If the process runs as the file's owner: the user bits.
2. If not, and one of its groups is the file's group: the group bits.
3. If not: the other bits.

It takes the first that matches, not the most generous. An owner whose own bits are empty is refused, though everyone else may read:

```
$ chmod 044 own.txt
$ ls -l own.txt
----r--r-- 1 dev dev 7 Dec  8 18:09 own.txt
$ cat own.txt
cat: own.txt: Permission denied
```

`id` prints who you are to the kernel: your user id and every group you are in.",
        )
        .figure(
            fig("fs-perms"),
            "Press the nine bits to set a mode. Then pick who is asking, and read which triple the kernel uses and what it allows. Try a directory too.",
        )
        .goal(
            "make640",
            "A results file should be readable and writable by its owner, readable by its group, and closed to everyone else. Set that mode.",
            fig("fs-perms").set("mode", "000"),
            "mode=640",
            "`rw-` is 4 + 2 = 6, `r--` is 4 and `---` is 0: 640, the usual mode for data a team shares and nobody else should see. Reading the other way, split 640 into its digits and each digit into 4, 2 and 1.

`chmod` also takes the change by name: `chmod o-r file` takes read away from other and leaves the rest alone, and `chmod g+w file` gives the group write.",
        )
        .hint("Three presses: r and w in the first triple, r in the second.")
        .text(
            "On a directory the same three bits mean something else, because a directory's data is a table of names:

- **r**: read the table, which is what `ls` does.
- **w**: change the table: create, delete and rename entries. It works only together with x.
- **x**: look a name up in the table and go on to its inode. Without it you cannot `cd` into the directory or reach anything beneath it. It is called search permission.

Two consequences catch people out.

Deleting a file changes the **directory**, not the file. So `rm` needs w and x on the directory and nothing on the file itself. You can delete a file you may not read, and you cannot delete a file you may write if its directory is closed to you:

```
$ ls -ld vault vault/model.pt
dr-xr-xr-x 2 dev dev 4096 Dec  8 18:09 vault
-rw-rw-rw- 1 dev dev    5 Dec  8 18:09 vault/model.pt
$ rm -f vault/model.pt
rm: cannot remove 'vault/model.pt': Permission denied
```

And since a path is resolved one component at a time, opening `/data/team/run1/model.pt` needs x on **every** directory on the way: `/`, `data`, `team` and `run1`. If one is missing, the error is the same `Permission denied`, and the file's own mode will not explain it. `namei -l` prints the mode of each component and shows where the walk stops:

```
$ namei -l data/team/run1/model.pt
f: data/team/run1/model.pt
drwxr-xr-x dev dev data
drw------- dev dev team
                    run1 - Permission denied
```

Here `team` has r and w for its owner but no x, so nothing below it can be reached.",
        )
        .goal(
            "traverse",
            "This directory has mode 750. Colleagues outside the group need to open one file in it, whose name you will send them, but they must not be able to list the directory or change it. Give other exactly that.",
            fig("fs-perms").set("kind", "dir").set("mode", "750").set("who", "other"),
            "kind=dir&o=1",
            "x alone, mode 751. Others can pass through the directory to a name they already know, `ls` is refused because they lack r, and they cannot create or delete entries because they lack w. The file they open is then judged by its own bits. Home directories on shared machines are often 711 for this reason.

The opposite, r without x, is close to useless: the names can be listed, but nothing can be done with them.",
        )
        .hint("Which single bit lets a path pass through a directory?")
        .figure(
            fig("fs-path"),
            "daan, a member of group ml, runs `cat /data/team/run1/model.pt`. Each row is one step of the walk, with the triple that applies to him and the bit the step needs. Find where it stops. Press a bit to change it, and try the other users and commands.",
        )
        .goal(
            "onebit",
            "Make `cat` succeed for daan by changing one bit and no more.",
            fig("fs-path"),
            "ok=1&who=group&op=cat&changed_max=1",
            "The walk stops at `run1`, mode 700. daan is in the group, so the group triple `---` applies, and the step needs x. Turning on that one bit (`chmod g+x /data/team/run1`, mode 710) is enough: the file is 640, and its group triple already has r.

He does not need r on `run1`, because he names the file and never lists the directory. Changing the file's own mode would not have helped: the walk never got that far.",
        )
        .hint("Read down the rows to the first one marked missing. Which bit does that step need?")
        .multi(
            "truths",
            "Tick every statement that is true. The figure shows daan trying to delete the file; you can test the statements on it.",
            &[
                "To delete `model.pt`, daan needs w and x on `run1` and no permission at all on `model.pt`.",
                "sanne owns a file with mode 044 and is also in its group. The group triple lets her read it.",
                "With only x on a directory, you can read a file in it whose name you know (if the file's own mode allows), but you cannot list the directory.",
                "`chmod 777 model.pt` lets noor read the file, whatever the modes of the directories above it.",
                "root can read a file whose mode is 000.",
            ],
            &[0, 2, 4],
            "Deleting changes the directory's table, so only `run1` is asked: w and x there. The owner is judged by the user triple alone, and `---` refuses her. Being in the group does not help, because the kernel stops at the first class that matches.

x on a directory is exactly the right to look up a name you know. A file's mode is only the last check of the walk: noor is stopped at `team`, mode 750, long before `model.pt`. And root, user id 0, skips these checks: it reads and writes any file whatever the mode.",
        )
        .with(fig("fs-path").set("op", "rm"))
        .text(
            "Where does the mode of a new file come from? The program asks for one in its `open` or `mkdir` call, and almost every program asks for the same: 666 for a file, 777 for a directory. The kernel then clears every bit that is set in the process's **umask**:

```
mode = asked AND NOT umask
```

The usual umask is 022, which clears w for group and other:

```
$ umask
0022
$ touch f
$ mkdir d
$ stat -c '%a %A %n' f d
644 -rw-r--r-- f
755 drwxr-xr-x d
```

The umask belongs to the process and is inherited by its children: `umask 027` in a shell sets it for that shell and all it starts. It works bit by bit and can only clear. It is not a subtraction, and it never adds x to a file that did not ask for it. It applies when a file is created; a later `chmod` is not masked.",
        )
        .number(
            "umask027",
            "Your account on a cluster has `umask 027`. A training job saves a checkpoint with Python's `open(path, 'wb')`, which asks for 666. What mode does the file get? Answer in octal, as you would give it to `chmod`.",
            640.0,
            "",
            "027 in bits is 000 010 111: it clears w for the group and all three bits for other. 666 is 110 110 110. Bit by bit, the first 110 stays, the second loses its w and becomes 100, and the third loses everything: 640, `rw-r-----`. A directory under the same umask gets 777 AND NOT 027 = 750.

Subtracting the digits happens to give the same here, but it is not the rule: under umask 033 a file gets 644, not 633.",
        )
        .with(fig("fs-umask"))
        .hint("Write 0, 2 and 7 in three bits each. Every bit that is 1 there is cleared in 666.")
        .text(
            "Three more bits sit in front of the nine, as a fourth octal digit.

- **setuid** (4000) on a program: it runs as the file's owner, not as whoever starts it. `/usr/bin/passwd` is `-rwsr-xr-x root root`, with an `s` where the user's x would be. That is how you can change your own password in a file only root may write.
- **setgid** (2000) on a directory: what is created inside gets the directory's group, not the creator's own, and new subdirectories get the bit too. A shared project directory on a cluster works this way.
- **sticky** (1000) on a directory: an entry may be removed or renamed only by the file's owner, the directory's owner or root. `/tmp` is `drwxrwxrwt`: everyone may create files there, and nobody may delete another's.

```
$ chmod 2775 shared
$ ls -ld shared
drwxrwsr-x 2 dev dev 4096 Dec  8 18:09 shared
```

For a team directory, set the group with `chgrp ml shared`, then the mode 2775, or 2770 to shut others out. The members also need a umask of 002 or 007, or the files they create will not be writable by the group.

`chgrp` may be used by the file's owner, to a group the owner is in. `chown`, which changes the owner, is for root alone. And **root**, user id 0, skips the permission checks altogether: it can read and write any file whatever its mode. That is why `sudo` makes a `Permission denied` go away without telling you which bit was missing.",
        )
        .text(
            r#"One layer is left: what a running process holds. Opening a file makes a chain of three things.

1. A **file descriptor**: a small number in the process's own table. 0, 1 and 2 are standard input, output and error; the next `open` returns 3.
2. An **open file description**, in the kernel: the current **offset** in the file and the flags it was opened with, such as read-only or append.
3. The **inode**.

Several descriptors can lead to one description, and several descriptions to one inode:

- `dup`, and the shell's `2>&1`, make a second descriptor for the same description.
- `fork` copies the whole descriptor table, so parent and child share every description.
- A second `open` of the same file makes a new description, with its own offset.

Two descriptors that share a description share its offset: a read through one moves the other.

```python
import os

a = os.open("off.txt", os.O_RDONLY)
b = os.dup(a)
c = os.open("off.txt", os.O_RDONLY)

print(os.read(a, 4))
print(os.read(b, 4))
print(os.read(c, 4))
```"#,
        )
        .choice(
            "offset",
            "`off.txt` holds the ten bytes `abcdefghij`. What do the three lines print?",
            &[
                "`b'abcd'`, then `b'abcd'`, then `b'abcd'`",
                "`b'abcd'`, then `b'efgh'`, then `b'abcd'`",
                "`b'abcd'`, then `b'efgh'`, then `b'ij'`",
                "`b'abcd'`, then `b'abcd'`, then `b'efgh'`",
            ],
            1,
            "`a` and `b` are two descriptors for one open file description, so they share one offset: the read through `a` moves it to 4, and the read through `b` carries on from there. `c` came from its own `open`, so it has its own description and starts at 0. All three lead to the same inode.

Two things you have met follow from this. `cmd > out.log 2>&1` gives both streams one description, so their lines land one after the other, while `cmd > out.log 2> out.log` opens the file twice, each with an offset that starts at 0, and the two streams overwrite each other. And a PyTorch dataset should open its files inside each `DataLoader` worker: when the workers are made by `fork`, a file opened before the fork is one description shared by all of them, and each worker's reads move the offset under the others.",
        )
        .text(
            "Last, where the inodes live. Linux has one tree of names, starting at `/`, and many filesystems. Each is **mounted** on a directory, and from that directory down the names belong to it. A path crosses from one to the next without any sign.

```
$ df -hT / /tmp /dev/shm
Filesystem     Type   Size  Used Avail Use% Mounted on
/dev/sda1      ext4    48G   28G   20G  60% /
tmpfs          tmpfs  5.9G  826M  5.1G  14% /tmp
tmpfs          tmpfs  5.9G     0  5.9G   0% /dev/shm
```

`findmnt` prints the whole tree, and `findmnt -T .` the filesystem you are standing in. The kinds you will meet:

- **ext4** and **XFS**: on a local disk.
- **tmpfs**: in memory. Fast, counted against RAM, and empty after a reboot.
- **NFS**: on a server, over the network, where every lookup can be a round trip. Home directories on a cluster are usually on a network filesystem.
- `/proc` and `/sys`: no storage at all. The kernel makes up their files when you read them, as you saw with `/proc/<pid>/fd`.

Parallel filesystems such as Lustre, which clusters use for scratch space, get a later course of their own.

An inode number means something only inside its own filesystem. That decides what `mv` costs:

- Inside one filesystem, `mv` is a `rename`: one directory entry goes, another appears, and the inode and its blocks stay where they are. It takes the same instant for 1 KiB as for 1 TiB, and it is atomic: other processes see the old name or the new one, never half.
- Across filesystems there is no inode to point at. `mv` copies every byte into a new inode, then unlinks the old one.

```
$ stat -c 'device %d, inode %i' m.bin
device 2049, inode 1068979
$ mv m.bin m2.bin
$ stat -c 'device %d, inode %i' m2.bin
device 2049, inode 1068979
$ mv m2.bin /tmp/tmp.u6UEcUgeOa/m3.bin
$ stat -c 'device %d, inode %i' /tmp/tmp.u6UEcUgeOa/m3.bin
device 37, inode 161864
```

This is the reason for a habit worth keeping: write a checkpoint to a temporary name **in the same directory**, then rename it over the old one. A job killed halfway leaves the old checkpoint whole.",
        )
        .text(
            "**What you can do now**

- Say what a name, an inode and a data block are, and read all three from `ls -li` and `stat`.
- Predict link counts, and say when removing a name frees space and when it does not.
- Explain a full disk that `du` cannot account for, and a `No space left on device` with gigabytes free.
- Turn a mode into octal and back, pick the triple that applies to a user, and work out a new file's mode from the umask.
- Find the component and the bit behind a `Permission denied`, on a file or on a directory.
- Tell a descriptor, an open file description and an inode apart, and say why `mv` is instant inside a filesystem and a copy across two.

Next: processes, signals and what the kernel schedules.",
        )
}

// Modes.

const R: u16 = 4;
const W: u16 = 2;
const X: u16 = 1;
const LETTERS: [char; 3] = ['r', 'w', 'x'];

/// Nine permission bits as `ls -l` writes them ("rw-r-----").
fn letters(mode: u16) -> String {
    (0..9)
        .map(|i| {
            if mode >> (8 - i) & 1 == 1 {
                LETTERS[i % 3]
            } else {
                '-'
            }
        })
        .collect()
}

/// Three bits as letters ("r-x").
fn triple(bits: u16) -> String {
    letters(bits & 7).split_off(6)
}

/// The letters of the bits set in `bits` ("w", "x"), joined by `between`.
fn named(bits: u16, between: &str) -> String {
    let set: Vec<String> = LETTERS
        .iter()
        .enumerate()
        .filter(|(b, _)| bits & (4 >> b) != 0)
        .map(|(_, letter)| letter.to_string())
        .collect();
    set.join(between)
}

/// A mode from its octal digits ("640"), when they are one.
fn octal(text: &str) -> Option<u16> {
    u16::from_str_radix(text.trim(), 8)
        .ok()
        .filter(|mode| *mode <= 0o777)
}

/// The parameter `name` as a mode in octal, or `default`.
fn mode_of(spec: &FigureSpec, name: &str, default: u16) -> u16 {
    octal(spec.text(name, "")).unwrap_or(default)
}

/// A bit as the letter it shows: its own when on, a dash when off.
fn shown(on: bool, letter: char) -> String {
    String::from(if on { letter } else { '-' })
}

/// The class the kernel sorts a process into for one file: it uses that
/// class's three bits and no others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Class {
    Owner,
    Group,
    Other,
}

impl Class {
    const ALL: [Self; 3] = [Self::Owner, Self::Group, Self::Other];

    fn key(self) -> &'static str {
        match self {
            Self::Owner => "owner",
            Self::Group => "group",
            Self::Other => "other",
        }
    }

    /// What `ls -l` and `chmod` call its bits.
    fn title(self) -> &'static str {
        match self {
            Self::Owner => "user",
            Self::Group => "group",
            Self::Other => "other",
        }
    }

    /// Its three bits of `mode`.
    fn of(self, mode: u16) -> u16 {
        let shift = match self {
            Self::Owner => 6,
            Self::Group => 3,
            Self::Other => 0,
        };
        mode >> shift & 7
    }
}

// Nine bits to press.

/// A mode as nine bits, as octal and as `ls -l` writes it, with what it
/// lets one kind of user do to a file or to a directory.
#[derive(Clone, Debug)]
pub struct Perms {
    mode: u16,
    who: Class,
    dir: bool,
}

impl Perms {
    /// `mode` in octal, `who` (`owner`, `group` or `other`) and `kind`
    /// (`file` or `dir`).
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            mode: mode_of(spec, "mode", 0o644),
            who: Class::ALL
                .into_iter()
                .find(|c| c.key() == spec.text("who", "owner"))
                .unwrap_or(Class::Owner),
            dir: spec.text("kind", "file") == "dir",
        }
    }

    /// What the bits that apply allow: reading, changing, and running or
    /// passing through. On a directory w does nothing without x.
    fn can(&self) -> [bool; 3] {
        let bits = self.who.of(self.mode);
        let (r, w, x) = (bits & R != 0, bits & W != 0, bits & X != 0);
        if self.dir { [r, w && x, x] } else { [r, w, x] }
    }

    fn deeds(&self) -> [&'static str; 3] {
        if self.dir {
            [
                "list the names in it (ls)",
                "create, delete, rename entries",
                "pass through it to what is inside",
            ]
        } else {
            [
                "read its contents",
                "change its contents",
                "run it as a program",
            ]
        }
    }

    fn asker(&self) -> &'static str {
        match self.who {
            Class::Owner => "the owner",
            Class::Group => "a group member",
            Class::Other => "anyone else",
        }
    }

    /// The mode as `ls -l` prints it, type and all.
    fn listed(&self) -> String {
        format!("{}{}", if self.dir { 'd' } else { '-' }, letters(self.mode))
    }

    /// One thing worth knowing about the bits as they stand.
    fn note(&self) -> &'static str {
        let bits = self.who.of(self.mode);
        match (self.dir, bits & R != 0, bits & W != 0, bits & X != 0) {
            (false, ..) => "Deleting this file is decided by its directory's bits, not these.",
            (true, _, true, false) => "w alone does nothing here: changing an entry needs x too.",
            (true, true, _, false) => "Names only: without x, ls -l cannot read sizes or owners.",
            (true, ..) => "Deleting a file in here needs w and x here, nothing on the file.",
        }
    }
}

impl Figure for Perms {
    fn size(&self) -> (u32, u32) {
        (400, 274)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let cell = 38.0;
        for (c, class) in Class::ALL.into_iter().enumerate() {
            let x0 = 15.0 + c as f64 * (3.0 * cell + 14.0);
            let applies = class == self.who;
            let bits = class.of(self.mode);
            svg.text(
                (x0 + 1.5 * cell, 13.0),
                if applies {
                    "lf-mid lf-small lf-bold lf-accent"
                } else {
                    "lf-mid lf-small lf-muted"
                },
                if class == Class::Owner {
                    "user (the owner)"
                } else {
                    class.title()
                },
            );
            if applies {
                svg.rect(
                    (x0 - 4.0, 19.0, 3.0 * cell + 8.0, 54.0),
                    9.0,
                    "lf-clear lf-chosen",
                );
            }
            for (b, letter) in LETTERS.into_iter().enumerate() {
                let bit = 8 - (c * 3 + b);
                let on = self.mode >> bit & 1 == 1;
                let x = x0 + b as f64 * cell;
                let label = format!(
                    "{} {letter}: {}",
                    class.title(),
                    if on { "on" } else { "off" }
                );
                svg.hit(&format!("bit:{bit}"), &label, |s| {
                    s.rect(
                        (x + 2.0, 24.0, cell - 4.0, 44.0),
                        6.0,
                        if on { "lf-bit lf-on" } else { "lf-bit" },
                    );
                    s.text(
                        (x + cell / 2.0, 53.0),
                        if on {
                            "lf-mid lf-digit lf-on-ink"
                        } else {
                            "lf-mid lf-digit lf-muted"
                        },
                        &shown(on, letter),
                    );
                });
            }
            svg.text(
                (x0 + 1.5 * cell, 90.0),
                "lf-mid lf-small lf-muted",
                &format!("{} + {} + {} = {bits}", bits & R, bits & W, bits & X),
            );
        }
        svg.text(
            (110.0, 108.0),
            "lf-mid lf-small lf-muted",
            "in octal, for chmod",
        );
        svg.text(
            (110.0, 128.0),
            "lf-mid lf-big lf-mono",
            &format!("chmod {:03o}", self.mode),
        );
        svg.text(
            (290.0, 108.0),
            "lf-mid lf-small lf-muted",
            if self.dir {
                "as ls -l prints a directory"
            } else {
                "as ls -l prints a file"
            },
        );
        svg.text((290.0, 128.0), "lf-mid lf-big lf-mono", &self.listed());
        svg.line((10.0, 140.0), (390.0, 140.0), "lf-rule");
        let asker = self.asker();
        svg.text(
            (200.0, 158.0),
            "lf-mid",
            &format!(
                "{}{} asks: the kernel uses the {} bits, {}",
                asker[..1].to_uppercase(),
                &asker[1..],
                self.who.title(),
                triple(self.who.of(self.mode))
            ),
        );
        let bits = self.who.of(self.mode);
        for (i, (deed, can)) in self.deeds().into_iter().zip(self.can()).enumerate() {
            let y = 168.0 + 27.0 * i as f64;
            svg.rect(
                (10.0, y, 380.0, 23.0),
                5.0,
                if can { "lf-fill-good" } else { "lf-fill-bad" },
            );
            svg.text((20.0, y + 16.0), "", deed);
            let verdict = match (can, self.dir && i == 1 && bits & W != 0) {
                (true, _) => "yes",
                (false, true) => "no: w needs x",
                (false, false) => "no",
            };
            svg.text((380.0, y + 16.0), "lf-end lf-bold", verdict);
        }
        svg.text((200.0, 264.0), "lf-mid lf-small lf-muted", self.note());
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let who = Class::ALL.iter().position(|c| *c == self.who).unwrap_or(0);
        vec![
            pick(
                "who",
                "Who asks",
                &["Owner", "Group member", "Anyone else"],
                who,
            ),
            pick(
                "kind",
                "It is a",
                &["File", "Directory"],
                usize::from(self.dir),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(bit) = action.hit("bit:").and_then(|b| b.parse::<u32>().ok())
            && bit < 9
        {
            self.mode ^= 1 << bit;
        }
        if let Some(who) = action.picked("who") {
            self.who = Class::ALL[who.min(2)];
        }
        if let Some(kind) = action.picked("kind") {
            self.dir = kind == 1;
        }
    }

    fn readout(&self) -> String {
        let said: Vec<String> = self
            .deeds()
            .into_iter()
            .zip(self.can())
            .map(|(deed, can)| format!("{} {deed}", if can { "can" } else { "cannot" }))
            .collect();
        format!(
            "Mode {:03o} on a {} ({}): {} is judged by the {} bits {}, so {}, {} and {}.",
            self.mode,
            if self.dir { "directory" } else { "file" },
            self.listed(),
            self.asker(),
            self.who.title(),
            triple(self.who.of(self.mode)),
            said[0],
            said[1],
            said[2]
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let can = self.can();
        let digit = |class: Class, want: &str| want.parse() == Ok(class.of(self.mode));
        all_wanted(goal, |key, want| match key {
            "mode" => octal(want) == Some(self.mode),
            "kind" => (want == "dir" && self.dir) || (want == "file" && !self.dir),
            "who" => want == self.who.key(),
            "u" => digit(Class::Owner, want),
            "g" => digit(Class::Group, want),
            "o" => digit(Class::Other, want),
            "read" => (want == "1") == can[0],
            "write" => (want == "1") == can[1],
            "exec" => (want == "1") == can[2],
            _ => false,
        })
    }
}

// A filesystem small enough to see whole.

/// How many inodes the small filesystem has, the directory's among them.
const FS_INODES: usize = 6;
const FS_BLOCKS: usize = 12;
/// How many names the drawing has room for.
const FS_NAMES: usize = 7;
/// The directory's own inode, and the first number given to a file.
const DIR_INODE: u32 = 2;
const FIRST_INODE: u32 = 11;
/// The process that opens and closes a file.
const SERVICE: u32 = 811;

/// What an inode of the small filesystem is.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Held {
    /// A regular file, with data blocks.
    File,
    /// A symbolic link: the path it stores, a name in the same directory.
    Path(String),
}

#[derive(Clone, Debug)]
struct Inode {
    number: u32,
    held: Held,
    /// How many names lead to it.
    links: u32,
    /// Whether the process has it open.
    open: bool,
}

/// One directory, its inodes and their blocks, and one process: names are
/// added and removed, and the inode and block counts follow.
#[derive(Clone, Debug)]
pub struct TinyFs {
    /// The directory's table: each name and the inode it points to.
    names: Vec<(String, u32)>,
    /// The inodes in use, besides the directory's own, by number.
    inodes: Vec<Inode>,
    /// The inode each block belongs to; 0 is a free block.
    blocks: [u32; FS_BLOCKS],
    chosen: usize,
    /// The inode the process has open, as its descriptor 3.
    fd: Option<u32>,
    /// How many hard and symbolic links have been made, to name the next.
    hard: u32,
    soft: u32,
    /// The last thing done and what came of it.
    command: String,
    effect: String,
    /// The last command failed for want of an inode.
    refused: bool,
}

impl TinyFs {
    /// `open` set: the process starts with `app.log` open.
    pub fn new(spec: &FigureSpec) -> Self {
        let open = spec.flag("open");
        let (log, model) = (FIRST_INODE, FIRST_INODE + 1);
        let mut blocks = [0; FS_BLOCKS];
        blocks[0] = DIR_INODE;
        blocks[1..5].fill(log);
        blocks[5..8].fill(model);
        let file = |number, open| Inode {
            number,
            held: Held::File,
            links: 1,
            open,
        };
        Self {
            names: vec![("app.log".to_owned(), log), ("model.pt".to_owned(), model)],
            inodes: vec![file(log, open), file(model, false)],
            blocks,
            chosen: 0,
            fd: open.then_some(log),
            hard: 0,
            soft: 0,
            command: String::new(),
            effect: String::new(),
            refused: false,
        }
    }

    fn inode(&self, number: u32) -> Option<&Inode> {
        self.inodes.iter().find(|n| n.number == number)
    }

    fn blocks_of(&self, number: u32) -> usize {
        self.blocks.iter().filter(|b| **b == number).count()
    }

    /// What `df` reports: every block that belongs to an inode.
    fn used_blocks(&self) -> usize {
        self.blocks.iter().filter(|b| **b != 0).count()
    }

    fn free_blocks(&self) -> usize {
        FS_BLOCKS - self.used_blocks()
    }

    fn used_inodes(&self) -> usize {
        self.inodes.len() + 1
    }

    fn free_inodes(&self) -> usize {
        FS_INODES - self.used_inodes()
    }

    /// What `du` finds: the directory's own block, and the blocks of each
    /// inode a name leads to, counted once however many names it has.
    fn du(&self) -> usize {
        1 + self
            .inodes
            .iter()
            .filter(|n| n.links > 0)
            .map(|n| self.blocks_of(n.number))
            .sum::<usize>()
    }

    /// Blocks that belong to a file with no name left, still held open.
    fn held(&self) -> usize {
        self.used_blocks() - self.du()
    }

    fn orphans(&self) -> usize {
        self.inodes.iter().filter(|n| n.links == 0).count()
    }

    /// The file a name leads to, following symbolic links.
    fn resolve(&self, name: &str) -> Option<u32> {
        let mut name = name;
        for _ in 0..=FS_NAMES {
            let number = self.names.iter().find(|(n, _)| n == name)?.1;
            match &self.inode(number)?.held {
                Held::File => return Some(number),
                Held::Path(to) => name = to.as_str(),
            }
        }
        None
    }

    /// Whether a name is a symbolic link whose path leads nowhere.
    fn dangles(&self, name: &str, number: u32) -> bool {
        self.inode(number)
            .is_some_and(|n| n.held != Held::File && self.resolve(name).is_none())
    }

    fn dangling(&self) -> usize {
        self.names
            .iter()
            .filter(|(name, number)| self.dangles(name, *number))
            .count()
    }

    /// The lowest inode number not in use, when an inode is free.
    fn fresh_inode(&self) -> Option<u32> {
        (FIRST_INODE..)
            .take(FS_INODES - 1)
            .find(|number| self.inode(*number).is_none())
    }

    /// Frees inode `number` and its blocks when nothing holds it any more:
    /// no name and no open descriptor. Says whether it did.
    fn release(&mut self, number: u32) -> bool {
        let Some(at) = self.inodes.iter().position(|n| n.number == number) else {
            return false;
        };
        if self.inodes[at].links > 0 || self.inodes[at].open {
            return false;
        }
        self.inodes.remove(at);
        for block in &mut self.blocks {
            if *block == number {
                *block = 0;
            }
        }
        true
    }

    /// `ln`: one more name for the chosen name's inode.
    fn link(&mut self) {
        let Some((name, number)) = self.names.get(self.chosen).cloned() else {
            return;
        };
        if self.names.len() >= FS_NAMES {
            return;
        }
        let Some(inode) = self
            .inodes
            .iter_mut()
            .find(|n| n.number == number && n.held == Held::File)
        else {
            return;
        };
        inode.links += 1;
        let links = inode.links;
        self.hard += 1;
        let new = format!("hard{}", self.hard);
        self.command = format!("$ ln {name} {new}");
        self.effect =
            format!("Inode {number} gains a name: link count {links}. No inode or block is used.");
        self.names.push((new, number));
        self.refused = false;
    }

    /// `ln -s`: a new inode that stores the chosen name as a path.
    fn symlink(&mut self) {
        let Some((name, _)) = self.names.get(self.chosen).cloned() else {
            return;
        };
        if self.names.len() >= FS_NAMES {
            return;
        }
        let new = format!("sym{}", self.soft + 1);
        self.command = format!("$ ln -s {name} {new}");
        let Some(number) = self.fresh_inode() else {
            self.effect = format!(
                "No space left on device: every inode is in use. {} still free.",
                counted(self.free_blocks(), "block is", "blocks are")
            );
            self.refused = true;
            return;
        };
        self.soft += 1;
        self.effect = format!("New inode {number} stores the path \"{name}\". It needs no block.");
        self.inodes.push(Inode {
            number,
            held: Held::Path(name),
            links: 1,
            open: false,
        });
        self.inodes.sort_by_key(|n| n.number);
        self.names.push((new, number));
        self.refused = false;
    }

    /// `rm`: the chosen name goes, and its inode with it when that was the
    /// last name and nobody has the file open.
    fn remove(&mut self) {
        if self.chosen >= self.names.len() {
            return;
        }
        let (name, number) = self.names.remove(self.chosen);
        self.chosen = self.chosen.min(self.names.len().saturating_sub(1));
        self.command = format!("$ rm {name}");
        self.refused = false;
        let blocks = self.blocks_of(number);
        let Some(inode) = self.inodes.iter_mut().find(|n| n.number == number) else {
            return;
        };
        inode.links -= 1;
        let (links, open) = (inode.links, inode.open);
        self.effect = if links > 0 {
            format!("Inode {number} loses a name: link count {links}. Nothing is freed.")
        } else if open {
            format!(
                "Link count 0, but process {SERVICE} has it open: {} in use.",
                counted(blocks, "block stays", "blocks stay")
            )
        } else {
            self.release(number);
            format!(
                "Link count 0 and nobody has it open: inode {number} and {} freed.",
                counted(blocks, "block", "blocks")
            )
        };
    }

    /// The process closes the file it has open, or opens the chosen name.
    fn open_or_close(&mut self) {
        self.refused = false;
        if let Some(number) = self.fd.take() {
            self.command = format!("process {SERVICE}: close(3)");
            let blocks = self.blocks_of(number);
            let mut links = 0;
            if let Some(inode) = self.inodes.iter_mut().find(|n| n.number == number) {
                inode.open = false;
                links = inode.links as usize;
            }
            self.effect = if self.release(number) {
                format!(
                    "Its last user is gone: inode {number} and {} freed.",
                    counted(blocks, "block", "blocks")
                )
            } else {
                format!(
                    "Inode {number} still has {}: nothing is freed.",
                    counted(links, "name", "names")
                )
            };
            return;
        }
        let Some((name, _)) = self.names.get(self.chosen).cloned() else {
            return;
        };
        self.command = format!("process {SERVICE}: open(\"{name}\")");
        let Some(number) = self.resolve(&name) else {
            self.effect = "No such file or directory: the stored path leads to no name.".to_owned();
            return;
        };
        if let Some(inode) = self.inodes.iter_mut().find(|n| n.number == number) {
            inode.open = true;
        }
        self.fd = Some(number);
        self.effect = format!("It gets descriptor 3, which leads to inode {number}.");
    }

    fn draw_names(&self, svg: &mut Svg) {
        svg.text(
            (4.0, 13.0),
            "lf-small lf-muted",
            "directory /data (inode 2)",
        );
        let row = |i: usize| 20.0 + 27.0 * i as f64;
        for (i, (_, number)) in self.names.iter().enumerate() {
            if let Some(j) = self.inodes.iter().position(|n| n.number == *number) {
                svg.line(
                    (112.0, row(i) + 12.0),
                    (136.0, 37.5 + 39.0 * j as f64),
                    if i == self.chosen {
                        "lf-accent-line lf-thin"
                    } else {
                        "lf-line lf-thin"
                    },
                );
            }
        }
        for (i, (name, number)) in self.names.iter().enumerate() {
            let chosen = i == self.chosen;
            let label = format!("{name}, a name for inode {number}: choose it");
            svg.hit(&format!("name:{i}"), &label, |s| {
                s.rect(
                    (4.0, row(i), 108.0, 24.0),
                    5.0,
                    if chosen { "lf-bit lf-chosen" } else { "lf-bit" },
                );
                s.text(
                    (10.0, row(i) + 16.0),
                    if chosen {
                        "lf-mono lf-small lf-bold"
                    } else {
                        "lf-mono lf-small"
                    },
                    name,
                );
                s.text(
                    (106.0, row(i) + 16.0),
                    "lf-end lf-mono lf-small lf-muted",
                    &number.to_string(),
                );
            });
        }
        if self.names.is_empty() {
            svg.text((58.0, 36.0), "lf-mid lf-small lf-muted", "no names left");
        }
    }

    fn draw_inodes(&self, svg: &mut Svg) {
        svg.text((304.0, 13.0), "lf-end lf-small lf-muted", "inodes");
        for (j, inode) in self.inodes.iter().enumerate() {
            let y = 20.0 + 39.0 * j as f64;
            let orphan = inode.links == 0;
            let blocks = counted(self.blocks_of(inode.number), "block", "blocks");
            let (class, kind, detail, bad) = match (&inode.held, orphan, inode.open) {
                (Held::File, true, _) => (
                    "lf-fill-warn",
                    "file",
                    format!("{blocks} · no name, still open"),
                    false,
                ),
                (Held::File, false, true) => {
                    ("lf-c2", "file", format!("{blocks} · open as fd 3"), false)
                }
                (Held::File, false, false) => {
                    ("lf-c2", "file", format!("{blocks} · not open"), false)
                }
                (Held::Path(to), ..) => {
                    let gone = self.resolve(to).is_none();
                    let detail = if gone {
                        format!("path {to}: no such name")
                    } else {
                        format!("stores the path {to}")
                    };
                    ("lf-c4", "symlink", detail, gone)
                }
            };
            svg.rect((136.0, y, 168.0, 35.0), 5.0, class);
            svg.text(
                (143.0, y + 14.0),
                "lf-small lf-bold",
                &format!("inode {} · {kind}", inode.number),
            );
            svg.text(
                (297.0, y + 14.0),
                "lf-end lf-small lf-bold",
                &format!("links {}", inode.links),
            );
            svg.text(
                (143.0, y + 28.0),
                if bad { "lf-small lf-bad" } else { "lf-small" },
                &detail,
            );
        }
    }

    fn draw_blocks(&self, svg: &mut Svg) {
        svg.text((396.0, 13.0), "lf-end lf-small lf-muted", "4 KiB blocks");
        for (i, owner) in self.blocks.iter().enumerate() {
            let (x, y) = (316.0 + 27.0 * (i % 3) as f64, 20.0 + 27.0 * (i / 3) as f64);
            let class = match (*owner, self.inode(*owner)) {
                (0, _) => "lf-box",
                (DIR_INODE, _) => "lf-c1",
                (_, Some(inode)) if inode.links == 0 => "lf-fill-warn",
                _ => "lf-c2",
            };
            svg.rect((x, y, 26.0, 26.0), 4.0, class);
            if *owner == 0 {
                svg.text((x + 13.0, y + 16.5), "lf-mid lf-tiny lf-muted", "free");
            } else {
                svg.text(
                    (x + 13.0, y + 17.0),
                    "lf-mid lf-mono lf-small",
                    &owner.to_string(),
                );
            }
        }
        // Ends with the box under it, inside the figure.
        svg.text(
            (396.0, 142.0),
            "lf-end lf-small lf-muted",
            "by inode number",
        );
        svg.rect((316.0, 150.0, 80.0, 60.0), 5.0, "lf-box");
        svg.text(
            (356.0, 166.0),
            "lf-mid lf-small lf-bold",
            &format!("process {SERVICE}"),
        );
        match self.fd {
            Some(number) => {
                svg.text((356.0, 182.0), "lf-mid lf-small", "fd 3 is open");
                svg.text(
                    (356.0, 197.0),
                    "lf-mid lf-small",
                    &format!("on inode {number}"),
                );
            }
            None => {
                svg.text((356.0, 189.0), "lf-mid lf-small lf-muted", "no file open");
            }
        }
    }
}

impl Figure for TinyFs {
    fn size(&self) -> (u32, u32) {
        (400, 306)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        self.draw_names(&mut svg);
        self.draw_inodes(&mut svg);
        self.draw_blocks(&mut svg);
        svg.text(
            (200.0, 234.0),
            "lf-mid lf-bold",
            &format!(
                "df: {} of {FS_BLOCKS} blocks used · {} of {FS_INODES} inodes used",
                self.used_blocks(),
                self.used_inodes()
            ),
        );
        let (du, held) = (self.du(), self.held());
        if held > 0 {
            svg.text(
                (200.0, 253.0),
                "lf-mid lf-warn",
                &format!(
                    "du /data finds {}: {} to a file with no name",
                    counted(du, "block", "blocks"),
                    counted(held, "belongs", "belong")
                ),
            );
        } else {
            svg.text(
                (200.0, 253.0),
                "lf-mid",
                &format!(
                    "du /data finds {} by following the names",
                    counted(du, "block", "blocks")
                ),
            );
        }
        svg.line((10.0, 264.0), (390.0, 264.0), "lf-rule");
        if self.command.is_empty() {
            svg.text(
                (200.0, 284.0),
                "lf-mid lf-small lf-muted",
                "Press a name to choose it, then a button below.",
            );
        } else {
            svg.text((200.0, 281.0), "lf-mid lf-mono lf-small", &self.command);
            svg.text(
                (200.0, 298.0),
                if self.refused {
                    "lf-mid lf-small lf-bad"
                } else {
                    "lf-mid lf-small"
                },
                &self.effect,
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let chosen = self.names.get(self.chosen);
        let room = self.names.len() < FS_NAMES;
        let is_file = chosen
            .and_then(|(_, number)| self.inode(*number))
            .is_some_and(|n| n.held == Held::File);
        vec![
            button("link", "ln (hard link)", room && is_file),
            button("symlink", "ln -s (symbolic)", room && chosen.is_some()),
            button("remove", "rm", chosen.is_some()),
            button(
                "open",
                if self.fd.is_some() {
                    "Process: close"
                } else {
                    "Process: open"
                },
                self.fd.is_some() || chosen.is_some(),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.hit("name:").and_then(|i| i.parse::<usize>().ok())
            && i < self.names.len()
        {
            self.chosen = i;
        }
        match action.pressed() {
            Some("link") => self.link(),
            Some("symlink") => self.symlink(),
            Some("remove") => self.remove(),
            Some("open") => self.open_or_close(),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let used = self.used_blocks();
        let mut out = format!(
            "/data holds {}; df counts {used} of {FS_BLOCKS} blocks ({}) and {} of {FS_INODES} inodes in use, and du finds {}",
            counted(self.names.len(), "name", "names"),
            bytes(used as f64 * 4096.0),
            self.used_inodes(),
            counted(self.du(), "block", "blocks"),
        );
        let held = self.held();
        if held > 0 {
            out.push_str(&format!(
                ", because {} to a removed file that process {SERVICE} still has open",
                counted(held, "block belongs", "blocks belong")
            ));
        }
        out.push('.');
        if !self.command.is_empty() {
            out.push_str(&format!(
                " Last, {}: {}",
                self.command.trim_start_matches("$ "),
                self.effect
            ));
        }
        out
    }

    fn reached(&self, goal: &str) -> bool {
        let is = |want: &str, value: usize| want.parse() == Ok(value);
        all_wanted(goal, |key, want| match key {
            "free" => is(want, self.free_blocks()),
            "free_min" => want
                .parse::<usize>()
                .is_ok_and(|least| self.free_blocks() >= least),
            "inodes_free" => is(want, self.free_inodes()),
            "orphans" => is(want, self.orphans()),
            "held" => is(want, self.held()),
            "names" => is(want, self.names.len()),
            "dangling" => is(want, self.dangling()),
            "open" => (want == "1") == self.fd.is_some(),
            "refused" => (want == "1") == self.refused,
            _ => false,
        })
    }
}

// A path, one component at a time.

/// Who runs the command: three users, sorted into a class for each file,
/// and root, for whom nothing is checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asker {
    Owner,
    Group,
    Other,
    Root,
}

impl Asker {
    const ALL: [Self; 4] = [Self::Owner, Self::Group, Self::Other, Self::Root];

    fn key(self) -> &'static str {
        match self {
            Self::Owner => "owner",
            Self::Group => "group",
            Self::Other => "other",
            Self::Root => "root",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Owner => "sanne",
            Self::Group => "daan",
            Self::Other => "noor",
            Self::Root => "root",
        }
    }

    fn about(self) -> &'static str {
        match self {
            Self::Owner => "sanne owns team/, run1/ and model.pt",
            Self::Group => "daan is in group ml, the group of team/, run1/ and model.pt",
            Self::Other => "noor owns nothing here and is not in group ml",
            Self::Root => "root is user id 0: the kernel skips the checks for it",
        }
    }

    /// The class the kernel puts this user in for `part`.
    fn class(self, part: &Part) -> Class {
        match (self, part.team) {
            (Self::Owner, true) | (Self::Root, false) => Class::Owner,
            (Self::Group, true) => Class::Group,
            _ => Class::Other,
        }
    }
}

/// What is asked of the file at the end of the path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Read,
    Append,
    Remove,
}

impl Op {
    const ALL: [Self; 3] = [Self::Read, Self::Append, Self::Remove];

    fn key(self) -> &'static str {
        match self {
            Self::Read => "cat",
            Self::Append => "append",
            Self::Remove => "rm",
        }
    }

    /// The bits the step at part `at` needs: x to pass through a
    /// directory, then what the command does to the file, or, to remove
    /// it, to the directory that holds its name.
    fn needs(self, at: usize) -> u16 {
        match (self, at) {
            (Self::Remove, PARENT) => W | X,
            (_, 0..=PARENT) => X,
            (Self::Read, _) => R,
            (Self::Append, _) => W,
            (Self::Remove, _) => 0,
        }
    }

    fn command(self) -> String {
        match self {
            Self::Read => format!("cat {PATH}"),
            Self::Append => format!("echo hi >> {PATH}"),
            Self::Remove => format!("rm -f {PATH}"),
        }
    }

    /// The start of the program's complaint when it is refused.
    fn complaint(self) -> String {
        match self {
            Self::Read => format!("cat: {PATH}:"),
            Self::Append => format!("bash: {PATH}:"),
            Self::Remove => format!("rm: cannot remove '{PATH}':"),
        }
    }
}

/// One component of the path.
#[derive(Clone, Copy, Debug)]
struct Part {
    key: &'static str,
    shown: &'static str,
    /// Owned by sanne, group ml; the others belong to root, group root.
    team: bool,
}

const PATH: &str = "/data/team/run1/model.pt";
const PARTS: [Part; 5] = [
    Part {
        key: "root",
        shown: "/",
        team: false,
    },
    Part {
        key: "data",
        shown: "data/",
        team: false,
    },
    Part {
        key: "team",
        shown: "team/",
        team: true,
    },
    Part {
        key: "run1",
        shown: "run1/",
        team: true,
    },
    Part {
        key: "file",
        shown: "model.pt",
        team: true,
    },
];
/// The directory that holds the file's name, and the file.
const PARENT: usize = 3;
const FILE: usize = 4;
const PATH_MODES: [u16; 5] = [0o755, 0o755, 0o750, 0o700, 0o640];

/// A path resolved one component at a time for one user, with the bit
/// each step needs: it stops at the first step that lacks its bit.
#[derive(Clone, Debug)]
pub struct PathWalk {
    modes: [u16; 5],
    /// The modes it started with, to count what was changed.
    start: [u16; 5],
    who: Asker,
    op: Op,
}

impl PathWalk {
    /// `who` (`owner`, `group`, `other` or `root`), `op` (`cat`, `append`
    /// or `rm`), and a mode in octal for any of `root`, `data`, `team`,
    /// `run1` and `file`.
    pub fn new(spec: &FigureSpec) -> Self {
        let mut modes = PATH_MODES;
        for (mode, part) in modes.iter_mut().zip(PARTS) {
            *mode = mode_of(spec, part.key, *mode);
        }
        Self {
            modes,
            start: modes,
            who: Asker::ALL
                .into_iter()
                .find(|w| w.key() == spec.text("who", "group"))
                .unwrap_or(Asker::Group),
            op: Op::ALL
                .into_iter()
                .find(|o| o.key() == spec.text("op", "cat"))
                .unwrap_or(Op::Read),
        }
    }

    /// The three bits that apply to the user at part `at`.
    fn bits(&self, at: usize) -> u16 {
        self.who.class(&PARTS[at]).of(self.modes[at])
    }

    /// The bits the step at `at` needs and the user does not have there.
    fn missing(&self, at: usize) -> u16 {
        if self.who == Asker::Root {
            0
        } else {
            self.op.needs(at) & !self.bits(at)
        }
    }

    /// Where the walk stops: the first part whose step is refused.
    fn stop(&self) -> Option<usize> {
        (0..PARTS.len()).find(|at| self.missing(*at) != 0)
    }

    /// How many bits differ from the modes it started with.
    fn changed(&self) -> usize {
        self.modes
            .iter()
            .zip(self.start)
            .map(|(now, then)| (now ^ then).count_ones() as usize)
            .sum()
    }

    fn changed_text(&self) -> String {
        match self.changed() {
            0 => "no bit changed from the start".to_owned(),
            n => format!("{} changed from the start", counted(n, "bit", "bits")),
        }
    }

    fn draw_part(&self, svg: &mut Svg, at: usize, stop: Option<usize>) {
        let part = &PARTS[at];
        let y = 34.0 + 44.0 * at as f64;
        let reached = stop.is_none_or(|s| at <= s);
        let failed = stop == Some(at);
        let class = self.who.class(part);
        let needs = self.op.needs(at);
        svg.rect(
            (4.0, y, 392.0, 40.0),
            6.0,
            if failed {
                "lf-fill-bad"
            } else if reached {
                "lf-box"
            } else {
                "lf-soft"
            },
        );
        svg.text(
            (12.0, y + 17.0),
            if reached {
                "lf-mono lf-bold"
            } else {
                "lf-mono lf-bold lf-muted"
            },
            part.shown,
        );
        svg.text(
            (12.0, y + 32.0),
            "lf-small lf-muted",
            if part.team { "sanne:ml" } else { "root:root" },
        );
        svg.text(
            (106.0, y + 25.0),
            "lf-mono lf-muted",
            if at == FILE { "-" } else { "d" },
        );
        for (c, each) in Class::ALL.into_iter().enumerate() {
            svg.text(
                (120.0 + 30.0 * c as f64, y + 25.0),
                if each == class {
                    "lf-mono lf-bold lf-accent"
                } else {
                    "lf-mono lf-muted"
                },
                &triple(each.of(self.modes[at])),
            );
        }
        let bits = class.of(self.modes[at]);
        for (b, letter) in LETTERS.into_iter().enumerate() {
            let flag: u16 = 4 >> b;
            let on = bits & flag != 0;
            let x = 214.0 + 30.0 * b as f64;
            let mut look = String::from(if on { "lf-bit lf-on" } else { "lf-bit" });
            if reached && needs & flag != 0 {
                look.push_str(" lf-chosen");
            }
            let label = format!(
                "{}, {} {letter}: {}",
                part.shown,
                class.title(),
                if on { "on" } else { "off" }
            );
            svg.hit(&format!("bit:{at}:{b}"), &label, |s| {
                s.rect((x, y + 5.0, 28.0, 30.0), 5.0, &look);
                s.text(
                    (x + 14.0, y + 25.0),
                    if on {
                        "lf-mid lf-mono lf-bold lf-on-ink"
                    } else {
                        "lf-mid lf-mono lf-muted"
                    },
                    &shown(on, letter),
                );
            });
        }
        let need = match needs {
            0 => "asks nothing".to_owned(),
            bits => format!("needs {}", named(bits, " and ")),
        };
        svg.text((388.0, y + 17.0), "lf-end lf-small", &need);
        let (status, colour) = if !reached {
            ("not reached".to_owned(), "lf-muted")
        } else if self.who == Asker::Root {
            ("root: skipped".to_owned(), "lf-good")
        } else if failed {
            (
                format!("{} missing", named(self.missing(at), ", ")),
                "lf-bad",
            )
        } else {
            ("ok".to_owned(), "lf-good")
        };
        svg.text(
            (388.0, y + 32.0),
            &format!("lf-end lf-small lf-bold {colour}"),
            &status,
        );
    }
}

impl Figure for PathWalk {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text((200.0, 13.0), "lf-mid lf-small", self.who.about());
        svg.text((10.0, 29.0), "lf-tiny lf-muted", "name, owner:group");
        svg.text((106.0, 29.0), "lf-tiny lf-muted", "mode");
        svg.text(
            (258.0, 29.0),
            "lf-mid lf-tiny lf-muted",
            &format!("bits for {}: press", self.who.name()),
        );
        svg.text((388.0, 29.0), "lf-end lf-tiny lf-muted", "this step");
        let stop = self.stop();
        for at in 0..PARTS.len() {
            self.draw_part(&mut svg, at, stop);
        }
        svg.text(
            (200.0, 270.0),
            "lf-mid lf-mono lf-small",
            &format!(
                "{}{} {}",
                self.who.name(),
                if self.who == Asker::Root { '#' } else { '$' },
                self.op.command()
            ),
        );
        match stop {
            None => {
                svg.text(
                    (200.0, 296.0),
                    "lf-mid lf-bold lf-good",
                    if self.who == Asker::Root {
                        "It succeeds: root is not checked."
                    } else {
                        "It succeeds: every step has the bits it needs."
                    },
                );
                svg.text(
                    (200.0, 320.0),
                    "lf-mid lf-small lf-muted",
                    &self.changed_text(),
                );
            }
            Some(at) => {
                svg.text(
                    (200.0, 287.0),
                    "lf-mid lf-mono lf-small lf-bad",
                    &self.op.complaint(),
                );
                svg.text((200.0, 304.0), "lf-mid lf-bold lf-bad", "Permission denied");
                svg.text(
                    (200.0, 320.0),
                    "lf-mid lf-small lf-muted",
                    &format!("stopped at {} · {}", PARTS[at].shown, self.changed_text()),
                );
            }
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let who = Asker::ALL.iter().position(|w| *w == self.who).unwrap_or(1);
        let op = Op::ALL.iter().position(|o| *o == self.op).unwrap_or(0);
        vec![
            pick("who", "Who asks", &["sanne", "daan", "noor", "root"], who),
            pick("op", "Command", &["cat", "echo >>", "rm -f"], op),
            button("reset", "Put the modes back", self.changed() > 0),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some((at, b)) = action.hit("bit:").and_then(|rest| rest.split_once(':'))
            && let (Ok(at), Ok(b)) = (at.parse::<usize>(), b.parse::<usize>())
            && at < PARTS.len()
            && b < 3
        {
            let shift = match self.who.class(&PARTS[at]) {
                Class::Owner => 6,
                Class::Group => 3,
                Class::Other => 0,
            };
            self.modes[at] ^= (4 >> b) << shift;
        }
        if let Some(who) = action.picked("who") {
            self.who = Asker::ALL[who.min(3)];
        }
        if let Some(op) = action.picked("op") {
            self.op = Op::ALL[op.min(2)];
        }
        if action.pressed() == Some("reset") {
            self.modes = self.start;
        }
    }

    fn readout(&self) -> String {
        let lead = format!("{} runs {}", self.who.name(), self.op.command());
        let changed = self.changed_text();
        match self.stop() {
            None if self.who == Asker::Root => format!(
                "{lead}: it succeeds, because the kernel skips the permission checks for root; {changed}."
            ),
            None => format!(
                "{lead}: all {} steps of the walk have the bits they need, so it succeeds; {changed}.",
                PARTS.len()
            ),
            Some(at) => format!(
                "{lead}: the walk stops at {}, mode {:03o}, where the {} bits {} lack {}, so the answer is Permission denied; {changed}.",
                PARTS[at].shown,
                self.modes[at],
                self.who.class(&PARTS[at]).title(),
                triple(self.bits(at)),
                named(self.missing(at), " and ")
            ),
        }
    }

    fn reached(&self, goal: &str) -> bool {
        let stop = self.stop();
        all_wanted(goal, |key, want| match key {
            "ok" => (want == "1") == stop.is_none(),
            "who" => want == self.who.key(),
            "op" => want == self.op.key(),
            "stop" => stop.is_some_and(|at| PARTS[at].key == want),
            "changed" => want.parse() == Ok(self.changed()),
            "changed_max" => want
                .parse::<usize>()
                .is_ok_and(|most| self.changed() <= most),
            _ => false,
        })
    }
}

// The umask.

/// The umasks the control offers.
const UMASKS: [u16; 4] = [0o022, 0o027, 0o077, 0o002];

/// The mode a program asks for, the umask, and what the new file gets:
/// asked AND NOT umask, bit by bit.
#[derive(Clone, Debug)]
pub struct Umask {
    mask: u16,
    dir: bool,
}

impl Umask {
    /// `umask` in octal and `kind` (`file` or `dir`).
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            mask: mode_of(spec, "umask", 0o022),
            dir: spec.text("kind", "file") == "dir",
        }
    }

    /// What nearly every program asks for: 666 for a file, 777 for a
    /// directory.
    fn asked(&self) -> u16 {
        if self.dir { 0o777 } else { 0o666 }
    }

    fn result(&self) -> u16 {
        created(self.asked(), self.mask)
    }

    fn kind(&self) -> &'static str {
        if self.dir { "directory" } else { "file" }
    }

    /// The bits the umask takes away from what was asked, class by class
    /// ("group w and other rwx").
    fn cleared(&self) -> String {
        let gone = self.asked() & self.mask;
        let parts: Vec<String> = Class::ALL
            .into_iter()
            .filter(|class| class.of(gone) != 0)
            .map(|class| format!("{} {}", class.title(), named(class.of(gone), "")))
            .collect();
        if parts.is_empty() {
            "nothing that was asked for".to_owned()
        } else {
            parts.join(" and ")
        }
    }
}

/// The mode a new file gets: what the program asked for, less every bit
/// set in the umask.
fn created(asked: u16, umask: u16) -> u16 {
    asked & !umask & 0o777
}

impl Figure for Umask {
    fn size(&self) -> (u32, u32) {
        (400, 234)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let x_of = |i: usize| 100.0 + 30.0 * i as f64 + 10.0 * (i / 3) as f64;
        let (asked, result) = (self.asked(), self.result());
        for (c, class) in Class::ALL.into_iter().enumerate() {
            svg.text(
                (x_of(c * 3) + 45.0, 13.0),
                "lf-mid lf-small lf-muted",
                class.title(),
            );
        }
        for i in 0..9 {
            let (bit, letter, x) = (8 - i, LETTERS[i % 3], x_of(i));
            let wants = asked >> bit & 1 == 1;
            let masked = self.mask >> bit & 1 == 1;
            let kept = result >> bit & 1 == 1;
            svg.text(
                (x + 15.0, 29.0),
                "lf-mid lf-small lf-mono lf-muted",
                &letter.to_string(),
            );
            svg.rect((x + 1.0, 36.0, 28.0, 30.0), 5.0, "lf-box");
            svg.text(
                (x + 15.0, 58.0),
                if wants {
                    "lf-mid lf-digit"
                } else {
                    "lf-mid lf-digit lf-muted"
                },
                if wants { "1" } else { "0" },
            );
            let label = format!(
                "umask, {} {letter}: {}",
                Class::ALL[i / 3].title(),
                if masked { "1, cleared" } else { "0, kept" }
            );
            svg.hit(&format!("mask:{bit}"), &label, |s| {
                s.rect(
                    (x + 1.0, 76.0, 28.0, 30.0),
                    5.0,
                    if masked { "lf-bit lf-on" } else { "lf-bit" },
                );
                s.text(
                    (x + 15.0, 98.0),
                    if masked {
                        "lf-mid lf-digit lf-on-ink"
                    } else {
                        "lf-mid lf-digit lf-muted"
                    },
                    if masked { "1" } else { "0" },
                );
            });
            svg.rect(
                (x + 1.0, 122.0, 28.0, 30.0),
                5.0,
                match (wants, masked) {
                    (true, false) => "lf-fill-good",
                    (true, true) => "lf-fill-bad",
                    (false, _) => "lf-box",
                },
            );
            svg.text(
                (x + 15.0, 144.0),
                if kept {
                    "lf-mid lf-digit"
                } else {
                    "lf-mid lf-digit lf-muted"
                },
                if kept { "1" } else { "0" },
            );
            svg.text(
                (x + 15.0, 172.0),
                if kept {
                    "lf-mid lf-mono lf-bold"
                } else {
                    "lf-mid lf-mono lf-muted"
                },
                &shown(kept, letter),
            );
        }
        svg.line((100.0, 114.0), (390.0, 114.0), "lf-line");
        let rows = [
            (36.0, "program asks", asked),
            (76.0, "umask clears", self.mask),
            (122.0, "it is created", result),
        ];
        for (y, what, value) in rows {
            svg.text((6.0, y + 13.0), "lf-small lf-muted", what);
            svg.text((6.0, y + 28.0), "lf-mono lf-bold", &format!("{value:03o}"));
        }
        svg.text((6.0, 172.0), "lf-small lf-muted", "ls -l shows");
        svg.text(
            (200.0, 202.0),
            "lf-mid lf-big lf-mono",
            &format!("{asked:03o} AND NOT {:03o} = {result:03o}", self.mask),
        );
        svg.text(
            (200.0, 224.0),
            "lf-mid lf-small lf-muted",
            &format!("a 1 in the umask clears that bit of a new {}", self.kind()),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let preset = UMASKS.iter().position(|m| *m == self.mask);
        vec![
            pick(
                "kind",
                "New",
                &["File (asks 666)", "Directory (asks 777)"],
                usize::from(self.dir),
            ),
            pick(
                "umask",
                "umask",
                &["022", "027", "077", "002"],
                preset.unwrap_or(usize::MAX),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(bit) = action.hit("mask:").and_then(|b| b.parse::<u32>().ok())
            && bit < 9
        {
            self.mask ^= 1 << bit;
        }
        if let Some(kind) = action.picked("kind") {
            self.dir = kind == 1;
        }
        if let Some(preset) = action.picked("umask") {
            self.mask = UMASKS[preset.min(UMASKS.len() - 1)];
        }
    }

    fn readout(&self) -> String {
        format!(
            "A new {} asks for {:03o} ({}); umask {:03o} clears {}, so it is created as {:03o} ({}).",
            self.kind(),
            self.asked(),
            letters(self.asked()),
            self.mask,
            self.cleared(),
            self.result(),
            letters(self.result())
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "umask" => octal(want) == Some(self.mask),
            "result" => octal(want) == Some(self.result()),
            "kind" => (want == "dir" && self.dir) || (want == "file" && !self.dir),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use learn_types::{Answer, Step};

    use super::*;

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    /// The number a question of the lesson asks for.
    fn asked(lesson: &Lesson, key: &str) -> f64 {
        let id = format!("linux.files.{key}");
        match lesson.questions().find(|q| q.id == id).map(|q| &q.answer) {
            Some(Answer::Number { value, .. }) => *value,
            other => panic!("{key} is not a number: {other:?}"),
        }
    }

    /// The figure and the goal of a goal question of the lesson.
    fn goal(lesson: &Lesson, key: &str) -> (Box<dyn Figure>, String) {
        let id = format!("linux.files.{key}");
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

    #[test]
    fn a_mode_reads_both_ways() {
        assert_eq!(letters(0o640), "rw-r-----");
        assert_eq!(letters(0o755), "rwxr-xr-x");
        assert_eq!(letters(0o600), "rw-------");
        assert_eq!(letters(0o044), "---r--r--");
        assert_eq!(triple(5), "r-x");
        assert_eq!(named(W | X, " and "), "w and x");
        assert_eq!(octal("640"), Some(0o640));
        assert_eq!(octal("044"), Some(0o044));
        assert_eq!(octal("888"), None);
        assert_eq!(octal("2775"), None, "only the nine bits");
        assert_eq!(Class::Group.of(0o640), 4);
        assert_eq!(Class::Other.of(0o751), 1);
    }

    /// As `chmod 044 own.txt; cat own.txt` showed on the machine: the
    /// owner is refused though group and other may read.
    #[test]
    fn the_first_class_that_matches_decides() {
        let mut p = Perms::new(&fig("fs-perms").set("mode", "044"));
        assert!(p.reached("who=owner&read=0&mode=044"));
        assert!(p.readout().contains("cannot read its contents"));
        p.act(&choose("who", 1));
        assert!(p.reached("who=group&read=1&write=0"));
        p.act(&choose("who", 2));
        assert!(p.reached("who=other&read=1"));
    }

    #[test]
    fn a_directory_reads_its_bits_its_own_way() {
        let dir =
            |mode: &str| Perms::new(&fig("fs-perms").set("kind", "dir").set("mode", mode)).can();
        assert_eq!(dir("700"), [true, true, true]);
        // w without x changes nothing; r without x lists names only.
        assert_eq!(dir("200"), [false, false, false]);
        assert_eq!(dir("600"), [true, false, false]);
        assert_eq!(dir("300"), [false, true, true]);
        assert_eq!(dir("100"), [false, false, true]);
        let p = Perms::new(&fig("fs-perms").set("kind", "dir").set("mode", "600"));
        assert!(p.draw().contains("no: w needs x"));
        assert!(p.draw().contains("drw-------"));
        // On a file each bit stands alone.
        let file = Perms::new(&fig("fs-perms").set("mode", "200"));
        assert_eq!(file.can(), [false, true, false]);
    }

    #[test]
    fn the_permission_goals_can_be_reached() {
        let lesson = files();
        let (mut f, want) = goal(&lesson, "make640");
        assert!(!f.reached(&want));
        for bit in ["bit:8", "bit:7", "bit:5"] {
            f.act(&hit(bit));
        }
        assert!(f.reached(&want), "{}", f.readout());
        assert!(f.draw().contains("chmod 640"));
        assert!(f.draw().contains("-rw-r-----"));
        assert!(f.draw().contains("4 + 2 + 0 = 6"));

        let (mut f, want) = goal(&lesson, "traverse");
        assert!(!f.reached(&want));
        f.act(&hit("bit:0"));
        assert!(f.reached(&want), "{}", f.readout());
        assert!(
            f.readout()
                .starts_with("Mode 751 on a directory (drwxr-x--x)")
        );
        assert!(f.readout().contains("cannot list the names"));
        assert!(f.readout().contains("can pass through"));
        // Turning w on as well is no longer "exactly that".
        f.act(&hit("bit:1"));
        assert!(!f.reached(&want));
    }

    #[test]
    fn a_hard_link_is_a_name_and_a_symbolic_link_an_inode() {
        let mut fs = TinyFs::new(&fig("fs-inodes"));
        assert!(fs.reached("free=4&inodes_free=3&names=2&orphans=0&open=0"));
        assert_eq!((fs.used_blocks(), fs.du()), (8, 8));
        fs.act(&press("link"));
        assert!(
            fs.reached("free=4&inodes_free=3&names=3"),
            "{}",
            fs.readout()
        );
        assert_eq!(fs.inode(FIRST_INODE).map(|n| n.links), Some(2));
        fs.act(&press("symlink"));
        assert!(fs.reached("free=4&inodes_free=2&names=4&dangling=0"));
        // The link count counts hard links only.
        assert_eq!(fs.inode(FIRST_INODE).map(|n| n.links), Some(2));
        assert_eq!(
            fs.blocks_of(FIRST_INODE + 2),
            0,
            "a short path needs no block"
        );
        // Two names, one inode: du counts its blocks once.
        assert_eq!(fs.du(), 8);
        // Removing the first name frees nothing: the inode has another.
        fs.act(&press("remove"));
        assert!(fs.reached("free=4&names=3&orphans=0&dangling=1"));
        let drawn = fs.draw();
        assert!(drawn.contains("path app.log: no such name"));
        assert!(drawn.contains("links 1"));
        // Opening the dangling link fails; the other name still works.
        fs.act(&hit("name:2"));
        fs.act(&press("open"));
        assert!(fs.reached("open=0"), "{}", fs.readout());
        assert!(fs.readout().contains("No such file or directory"));
        fs.act(&hit("name:1"));
        fs.act(&press("open"));
        assert!(fs.reached("open=1"));
    }

    #[test]
    fn a_removed_file_lives_while_it_is_open() {
        let lesson = files();
        let (mut f, want) = goal(&lesson, "freed");
        assert!(!f.reached(&want));
        f.act(&press("remove"));
        // No name, still open: df and du part ways.
        assert!(
            f.reached("orphans=1&free=4&held=4&names=1"),
            "{}",
            f.readout()
        );
        assert!(!f.reached(&want));
        assert!(f.draw().contains("no name, still open"));
        assert!(f.draw().contains("df: 8 of 12 blocks used"));
        assert!(f.draw().contains("du /data finds 4 blocks"));
        assert!(
            f.readout()
                .contains("du finds 4 blocks, because 4 blocks belong")
        );
        f.act(&press("open"));
        assert!(f.reached(&want), "{}", f.readout());
        assert!(f.reached("free=8&inodes_free=4&open=0&held=0"));

        // Closing first and removing after frees it too.
        let mut fs = TinyFs::new(&fig("fs-inodes").set("open", 1));
        fs.act(&press("open"));
        assert!(fs.reached("free=4&open=0"));
        fs.act(&press("remove"));
        assert!(fs.reached("free=8&orphans=0"));
    }

    #[test]
    fn inodes_run_out_while_blocks_are_free() {
        let lesson = files();
        let (mut f, want) = goal(&lesson, "noinodes");
        assert!(!f.reached(&want));
        for _ in 0..3 {
            f.act(&press("symlink"));
        }
        assert!(f.reached("inodes_free=0&free=4&refused=0&names=5"));
        assert!(!f.reached(&want));
        f.act(&press("symlink"));
        assert!(f.reached(&want), "{}", f.readout());
        assert!(f.reached("names=5"), "nothing was made");
        assert!(f.draw().contains("No space left on device"));
        // A hard link needs no inode, so it still works.
        f.act(&press("link"));
        assert!(f.reached("names=6&inodes_free=0&refused=0"));
        // Removing a symbolic link gives its inode back.
        f.act(&hit("name:2"));
        f.act(&press("remove"));
        assert!(f.reached("inodes_free=1&free=4"));
    }

    #[test]
    fn the_small_filesystem_keeps_its_books() {
        // Whatever is pressed, every block belongs to a live inode and
        // the counts add up.
        let mut fs = TinyFs::new(&fig("fs-inodes"));
        let moves = [
            "link", "symlink", "open", "remove", "symlink", "link", "remove", "open", "remove",
            "remove", "open", "symlink", "remove", "remove", "remove", "open", "link",
        ];
        for (step, action) in moves.into_iter().enumerate() {
            fs.act(&hit(&format!("name:{}", step % 3)));
            fs.act(&press(action));
            for owner in fs.blocks {
                assert!(owner == 0 || owner == DIR_INODE || fs.inode(owner).is_some());
            }
            for inode in &fs.inodes {
                let names = fs.names.iter().filter(|(_, n)| *n == inode.number).count();
                assert_eq!(names, inode.links as usize, "{action}");
                assert!(
                    inode.links > 0 || inode.open,
                    "{action}: a dead inode stays"
                );
            }
            assert!(fs.used_inodes() <= FS_INODES && fs.names.len() <= FS_NAMES);
            assert_eq!(fs.used_blocks(), fs.du() + fs.held());
            assert!(!fs.draw().is_empty() && !fs.readout().is_empty());
        }
    }

    #[test]
    fn the_walk_stops_at_the_first_missing_bit() {
        let lesson = files();
        let (mut f, want) = goal(&lesson, "onebit");
        assert!(!f.reached(&want));
        assert!(f.reached("ok=0&stop=run1&who=group&op=cat&changed=0"));
        assert!(f.readout().contains("stops at run1/, mode 700"));
        assert!(f.readout().contains("the group bits --- lack x"));
        assert!(f.draw().contains("cat: /data/team/run1/model.pt:"));
        assert!(f.draw().contains("Permission denied"));
        // Opening the file's own mode wide does not help.
        for bit in ["bit:4:1", "bit:4:2"] {
            f.act(&hit(bit));
        }
        assert!(f.reached("ok=0&stop=run1&changed=2"));
        f.act(&press("reset"));
        assert!(f.reached("changed=0"));
        // The group's x on run1 does.
        f.act(&hit("bit:3:2"));
        assert!(f.reached(&want), "{}", f.readout());
        assert!(f.draw().contains("It succeeds"));
        // Two bits are one too many.
        f.act(&hit("bit:3:0"));
        assert!(f.reached("ok=1&changed=2") && !f.reached(&want));
    }

    #[test]
    fn each_user_is_judged_by_their_own_class() {
        let mut w = PathWalk::new(&fig("fs-path"));
        // sanne owns the lot.
        w.act(&choose("who", 0));
        assert!(w.reached("ok=1&who=owner"));
        // noor is other: team is 750.
        w.act(&choose("who", 2));
        assert!(w.reached("ok=0&stop=team&who=other"));
        // Even with the file wide open, noor never reaches it.
        let wide = PathWalk::new(&fig("fs-path").set("who", "other").set("file", "777"));
        assert!(wide.reached("ok=0&stop=team"));
        // root is not checked.
        w.act(&choose("who", 3));
        assert!(w.reached("ok=1&who=root"));
        assert!(w.draw().contains("root: skipped"));
        // A press changes the bits of the class that applies: for daan
        // on team, the group's.
        let mut w = PathWalk::new(&fig("fs-path"));
        w.act(&hit("bit:2:2"));
        assert_eq!(w.modes[2], 0o740);
        assert!(w.reached("ok=0&stop=team"));
        // And on /, which root owns, the other bits.
        w.act(&hit("bit:0:2"));
        assert_eq!(w.modes[0], 0o754);
        assert!(w.reached("stop=root&changed=2"));
    }

    #[test]
    fn deleting_asks_the_directory_and_not_the_file() {
        let lesson = files();
        let spec = lesson
            .questions()
            .find(|q| q.id == "linux.files.truths")
            .and_then(|q| q.figure.clone())
            .expect("the statements have a figure");
        let mut w = PathWalk::new(&spec);
        assert!(w.reached("op=rm&who=group&ok=0&stop=run1"));
        assert!(w.readout().contains("lack w and x"));
        assert!(
            w.draw()
                .contains("rm: cannot remove '/data/team/run1/model.pt':")
        );
        // x alone lets him through but not change the table.
        w.act(&hit("bit:3:2"));
        assert!(w.reached("ok=0&stop=run1"));
        assert!(w.readout().contains("lack w,"));
        // w and x on run1: the file goes, though daan may not write it.
        w.act(&hit("bit:3:1"));
        assert!(w.reached("ok=1"));
        assert_eq!(Class::Group.of(w.modes[FILE]) & W, 0);
        // Appending is another matter: that asks the file for w.
        w.act(&choose("op", 1));
        assert!(w.reached("op=append&ok=0&stop=file"));
        assert!(w.draw().contains("bash: /data/team/run1/model.pt:"));
        // Reading it works: 640 gives the group r.
        w.act(&choose("op", 0));
        assert!(w.reached("op=cat&ok=1"));
    }

    /// The modes `touch` and `mkdir` gave on the machine under each
    /// umask: 022, 027, 077, 002 and 007.
    #[test]
    fn the_umask_clears_bits() {
        let got = [
            (0o022, 0o644, 0o755),
            (0o027, 0o640, 0o750),
            (0o077, 0o600, 0o700),
            (0o002, 0o664, 0o775),
            (0o007, 0o660, 0o770),
        ];
        for (umask, file, dir) in got {
            assert_eq!(created(0o666, umask), file, "{umask:o}");
            assert_eq!(created(0o777, umask), dir, "{umask:o}");
        }
        // Not a subtraction.
        assert_eq!(created(0o666, 0o033), 0o644);

        let lesson = files();
        let mut u = Umask::new(&fig("fs-umask"));
        assert!(u.reached("umask=022&result=644&kind=file"));
        assert!(u.draw().contains("666 AND NOT 022 = 644"));
        assert_eq!(
            u.readout(),
            "A new file asks for 666 (rw-rw-rw-); umask 022 clears group w and other w, so it is created as 644 (rw-r--r--)."
        );
        u.act(&choose("umask", 1));
        assert!(u.reached("umask=027&result=640"));
        // The answer the lesson asks for, typed as octal digits.
        assert_eq!(asked(&lesson, "umask027").to_string(), "640");
        assert!(u.readout().contains("clears group w and other rw,"));
        u.act(&choose("kind", 1));
        assert!(u.reached("kind=dir&result=750"));
        assert!(u.readout().contains("other rwx"));
        // Pressing bits makes any umask: 027 to 007.
        u.act(&hit("mask:4"));
        assert!(u.reached("umask=007&result=770"));
        assert!(u.draw().contains("data-hit=\"mask:0\""));
        let none = Umask::new(&fig("fs-umask").set("umask", "000"));
        assert!(none.readout().contains("clears nothing that was asked for"));
    }

    #[test]
    fn the_numbers_asked_are_computed() {
        let lesson = files();
        // A new directory has 2 links, and one more for each subdirectory.
        let subdirectories = 2.0;
        assert_eq!(asked(&lesson, "dirlinks"), 2.0 + subdirectories);
        // Ten million files of 1 000 bytes, each in one 4 KiB block.
        let (count, size, block) = (10_000_000_f64, 1000_f64, 4096_f64);
        let on_disk = count * (size / block).ceil() * block;
        assert!((asked(&lesson, "tinyfiles") - on_disk / 1e9).abs() < 1e-9);
        assert!((1.0 - size / block - 0.756).abs() < 0.001, "three quarters");
        // One inode per 16 KiB on 100 GB: fewer than the files.
        let inodes = (100e9_f64 / 16_384.0).floor();
        assert_eq!(inodes, 6_103_515.0);
        assert!(inodes < count);
        // The machine's own figures: 8 units of 512 bytes are one block.
        assert_eq!(8 * 512, 4096);
        assert_eq!(bytes(8.0 * 4096.0), "32 KiB");
    }

    #[test]
    fn the_lesson_has_its_shape() {
        let lesson = files();
        assert_eq!(lesson.id, "linux.files");
        assert!(
            (18..=24).contains(&lesson.steps.len()),
            "{}",
            lesson.steps.len()
        );
        let questions = lesson.questions().count();
        assert!((8..=10).contains(&questions), "{questions}");
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        let sums = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert!(goals >= 2 && sums >= 3);
        let mut texts = 0;
        for step in &lesson.steps {
            texts = if matches!(step, Step::Text { .. }) {
                texts + 1
            } else {
                0
            };
            assert!(texts <= 2, "three text steps in a row");
        }
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("it ends with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.contains("Next: processes, signals"));
        // No dash longer than a hyphen, and every figure has the prefix.
        for step in &lesson.steps {
            let (text, spec) = match step {
                Step::Text { body } | Step::Do { body } => (body.clone(), None),
                Step::Figure { figure, caption } => (caption.clone(), Some(figure.clone())),
                Step::Question(q) => (
                    format!("{} {} {}", q.prompt, q.explain, q.hint),
                    q.figure.clone(),
                ),
            };
            assert!(!text.contains('—') && !text.contains('–'), "{text}");
            assert!(spec.is_none_or(|s| s.id.starts_with("fs-")));
        }
    }

    #[test]
    fn every_figure_fits_the_page() {
        for id in ["fs-perms", "fs-inodes", "fs-path", "fs-umask"] {
            let f = figure(&fig(id)).expect("the figure exists");
            let (w, h) = f.size();
            assert!(w <= 400 && h <= 340, "{id}");
            assert!(f.controls().len() <= 4, "{id}");
            assert!(f.readout().ends_with('.'), "{id}");
        }
        assert!(figure(&fig("fs-none")).is_none());
    }
}
