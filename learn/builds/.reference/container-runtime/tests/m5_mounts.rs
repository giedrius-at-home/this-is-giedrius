//! Milestone 5: the plan of mounts.
//!
//! Run with `cargo test --test m5_mounts`.
//!
//! Nothing is mounted here: the plan is a value. Milestone 8 carries it
//! out, on a machine that allows it.

use std::path::{Path, PathBuf};

use container_runtime::mounts::{
    DEV_SYMLINKS, DEVICES, MS_BIND, MS_NODEV, MS_NOEXEC, MS_NOSUID, MS_PRIVATE, MS_RDONLY, MS_REC,
    MS_REMOUNT, MS_STRICTATIME, Make, Mount, Plan, PlanError, overlay_options, plan,
};
use container_runtime::spec::{Bind, Spec};

fn paths(paths: &[&str]) -> Vec<PathBuf> {
    paths.iter().map(PathBuf::from).collect()
}

/// A spec with the root filesystem `rootfs` and nothing else.
fn rooted(rootfs: &str) -> Spec {
    Spec {
        rootfs: Some(PathBuf::from(rootfs)),
        ..Spec::new(vec!["/bin/sh".to_owned()])
    }
}

fn bind(source: &str, target: &str, read_only: bool) -> Bind {
    Bind {
        source: PathBuf::from(source),
        target: PathBuf::from(target),
        read_only,
    }
}

fn planned(spec: &Spec) -> Plan {
    plan(spec).unwrap_or_else(|e| panic!("there should be a plan, but: {e:?}"))
}

/// A mount with nothing to make, no type and no data.
fn bare(source: Option<&str>, target: &str, flags: u64) -> Mount {
    Mount {
        source: source.map(str::to_owned),
        target: PathBuf::from(target),
        fstype: None,
        flags,
        data: None,
        make: Make::Nothing,
    }
}

/// The first mount of every plan.
fn all_private() -> Mount {
    bare(None, "/", MS_REC | MS_PRIVATE)
}

fn proc_at(target: &str, make: Make) -> Mount {
    Mount {
        source: Some("proc".to_owned()),
        target: PathBuf::from(target),
        fstype: Some("proc".to_owned()),
        flags: MS_NOSUID | MS_NODEV | MS_NOEXEC,
        data: None,
        make,
    }
}

/// The mounts of `/proc` and `/dev` below the new root `root`.
fn proc_and_dev(root: &str) -> Vec<Mount> {
    let mut mounts = vec![
        proc_at(&format!("{root}/proc"), Make::Dir),
        Mount {
            source: Some("tmpfs".to_owned()),
            target: PathBuf::from(format!("{root}/dev")),
            fstype: Some("tmpfs".to_owned()),
            flags: MS_NOSUID | MS_STRICTATIME,
            data: Some("mode=755,size=65536k".to_owned()),
            make: Make::Dir,
        },
    ];
    for device in ["null", "zero", "full", "random", "urandom", "tty"] {
        mounts.push(Mount {
            source: Some(format!("/dev/{device}")),
            target: PathBuf::from(format!("{root}/dev/{device}")),
            fstype: None,
            flags: MS_BIND,
            data: None,
            make: Make::File,
        });
    }
    mounts.push(Mount {
        source: Some("tmpfs".to_owned()),
        target: PathBuf::from(format!("{root}/dev/shm")),
        fstype: Some("tmpfs".to_owned()),
        flags: MS_NOSUID | MS_NODEV | MS_NOEXEC,
        data: Some("mode=1777,size=65536k".to_owned()),
        make: Make::Dir,
    });
    mounts
}

fn dev_links(root: &str) -> Vec<(PathBuf, PathBuf)> {
    [
        ("fd", "/proc/self/fd"),
        ("stdin", "/proc/self/fd/0"),
        ("stdout", "/proc/self/fd/1"),
        ("stderr", "/proc/self/fd/2"),
    ]
    .iter()
    .map(|(name, target)| {
        (
            PathBuf::from(format!("{root}/dev/{name}")),
            PathBuf::from(target),
        )
    })
    .collect()
}

// The constants.

#[test]
fn the_devices_and_links_are_the_usual_ones() {
    assert_eq!(
        DEVICES,
        ["null", "zero", "full", "random", "urandom", "tty"]
    );
    assert_eq!(
        DEV_SYMLINKS,
        [
            ("fd", "/proc/self/fd"),
            ("stdin", "/proc/self/fd/0"),
            ("stdout", "/proc/self/fd/1"),
            ("stderr", "/proc/self/fd/2"),
        ]
    );
}

// The overlay's options.

#[test]
fn overlay_options_name_the_three_directories() {
    assert_eq!(
        overlay_options(
            &paths(&["/srv/rootfs"]),
            Path::new("/srv/scratch/upper"),
            Path::new("/srv/scratch/work")
        ),
        Ok("lowerdir=/srv/rootfs,upperdir=/srv/scratch/upper,workdir=/srv/scratch/work".to_owned())
    );
}

#[test]
fn overlay_options_list_the_top_layer_first() {
    // Layers are stacked lowest first; the kernel reads lowerdir from
    // the top down.
    assert_eq!(
        overlay_options(
            &paths(&["/l/1", "/l/2", "/l/3"]),
            Path::new("/s/upper"),
            Path::new("/s/work")
        ),
        Ok("lowerdir=/l/3:/l/2:/l/1,upperdir=/s/upper,workdir=/s/work".to_owned())
    );
    assert_eq!(
        overlay_options(&paths(&["/base", "/app"]), Path::new("/u"), Path::new("/w")),
        Ok("lowerdir=/app:/base,upperdir=/u,workdir=/w".to_owned())
    );
}

#[test]
fn overlay_options_refuse_what_the_option_text_cannot_hold() {
    let upper = Path::new("/s/upper");
    let work = Path::new("/s/work");
    let refused = |path: &str| Err(PlanError::BadOverlayPath(PathBuf::from(path)));

    assert_eq!(
        overlay_options(&paths(&["/l/a:b"]), upper, work),
        refused("/l/a:b"),
        "a colon would split one lower directory in two"
    );
    assert_eq!(
        overlay_options(&paths(&["/l/a,b"]), upper, work),
        refused("/l/a,b"),
        "a comma would start a new option"
    );
    assert_eq!(
        overlay_options(&paths(&["/l/ok"]), Path::new("/s/up,per"), work),
        refused("/s/up,per")
    );
    assert_eq!(
        overlay_options(&paths(&["/l/ok"]), upper, Path::new("/s/wo:rk")),
        refused("/s/wo:rk")
    );
    // Spaces and equals signs are only characters.
    assert_eq!(
        overlay_options(&paths(&["/my layers/a=b"]), upper, work),
        Ok("lowerdir=/my layers/a=b,upperdir=/s/upper,workdir=/s/work".to_owned())
    );
}

#[test]
fn overlay_options_need_absolute_paths_and_a_lower_directory() {
    let upper = Path::new("/s/upper");
    let work = Path::new("/s/work");
    assert_eq!(overlay_options(&[], upper, work), Err(PlanError::NoLower));
    assert_eq!(
        overlay_options(&paths(&["/l/1", "l/2"]), upper, work),
        Err(PlanError::NotAbsolute(PathBuf::from("l/2")))
    );
    assert_eq!(
        overlay_options(&paths(&["/l/1"]), Path::new("upper"), work),
        Err(PlanError::NotAbsolute(PathBuf::from("upper")))
    );
    assert_eq!(
        overlay_options(&paths(&["/l/1"]), upper, Path::new("./work")),
        Err(PlanError::NotAbsolute(PathBuf::from("./work")))
    );
}

#[test]
fn overlay_options_report_the_first_path_at_fault() {
    assert_eq!(
        overlay_options(
            &paths(&["/l/1", "/l/2,x", "rel"]),
            Path::new("up"),
            Path::new("/w:x")
        ),
        Err(PlanError::BadOverlayPath(PathBuf::from("/l/2,x"))),
        "the lower directories are looked at in their order, lowest first"
    );
    assert_eq!(
        overlay_options(&paths(&["/l/1"]), Path::new("up"), Path::new("/w:x")),
        Err(PlanError::NotAbsolute(PathBuf::from("up"))),
        "then the upper directory, then the work directory"
    );
}

// The plan without a root filesystem.

#[test]
fn without_a_rootfs_only_proc_is_mounted_anew() {
    let spec = Spec::new(vec!["/bin/sh".to_owned()]);
    assert_eq!(
        planned(&spec),
        Plan {
            dirs: Vec::new(),
            mounts: vec![all_private(), proc_at("/proc", Make::Nothing)],
            symlinks: Vec::new(),
            new_root: None,
        }
    );
}

#[test]
fn the_plan_does_not_depend_on_what_is_not_a_mount() {
    let mut spec = Spec::new(vec!["/bin/true".to_owned()]);
    let plain = planned(&spec);
    spec.hostname = "other".to_owned();
    spec.limits.memory = Some(1 << 20);
    spec.init = true;
    spec.userns = true;
    spec.cgroup_parent = PathBuf::from("/elsewhere");
    assert_eq!(planned(&spec), plain);
}

// The plan with a root filesystem.

#[test]
fn every_plan_starts_by_making_all_mounts_private() {
    let mut with_everything = rooted("/srv/rootfs");
    with_everything.overlay = Some(PathBuf::from("/srv/scratch"));
    with_everything.binds = vec![bind("/usr", "/usr", true)];
    for spec in [
        Spec::new(vec!["true".to_owned()]),
        rooted("/srv/rootfs"),
        with_everything,
    ] {
        let first = planned(&spec).mounts[0].clone();
        assert_eq!(
            first,
            all_private(),
            "before it, a mount would show on the host"
        );
        assert_eq!(first.flags, 16384 | 262_144, "MS_REC | MS_PRIVATE");
    }
}

#[test]
fn a_rootfs_is_bound_onto_itself_and_given_proc_and_dev() {
    let found = planned(&rooted("/srv/rootfs"));
    let mut mounts = vec![
        all_private(),
        bare(Some("/srv/rootfs"), "/srv/rootfs", MS_BIND | MS_REC),
    ];
    mounts.extend(proc_and_dev("/srv/rootfs"));
    assert_eq!(found.mounts.len(), 11);
    for (at, (found, expected)) in found.mounts.iter().zip(&mounts).enumerate() {
        assert_eq!(found, expected, "mount number {at}, counted from 0");
    }
    assert_eq!(
        found,
        Plan {
            dirs: Vec::new(),
            mounts,
            symlinks: dev_links("/srv/rootfs"),
            new_root: Some(PathBuf::from("/srv/rootfs")),
        }
    );
}

#[test]
fn the_flags_are_the_kernels_numbers() {
    let found = planned(&rooted("/r"));
    let flags: Vec<u64> = found.mounts.iter().map(|mount| mount.flags).collect();
    assert_eq!(
        flags,
        [
            16384 | 262_144, // everything private, recursively
            4096 | 16384,    // the root, bound with what is mounted in it
            2 | 4 | 8,       // proc: no set-user-ID, no devices, no programs
            2 | 16_777_216,  // /dev: no set-user-ID, strict access times
            4096,            // six devices, each bound
            4096,
            4096,
            4096,
            4096,
            4096,
            2 | 4 | 8, // /dev/shm
        ]
    );
}

#[test]
fn dev_must_allow_devices_and_shm_must_not() {
    let found = planned(&rooted("/r"));
    let dev = &found.mounts[3];
    assert_eq!(dev.target, Path::new("/r/dev"));
    assert_eq!(dev.flags & MS_NODEV, 0, "/dev/null must work as a device");
    let shm = found.mounts.last().unwrap();
    assert_eq!(shm.target, Path::new("/r/dev/shm"));
    assert_ne!(shm.flags & MS_NODEV, 0);
    assert_ne!(shm.flags & MS_NOEXEC, 0);
    assert_eq!(shm.data.as_deref(), Some("mode=1777,size=65536k"));
}

#[test]
fn an_overlay_is_the_root_in_place_of_the_bind() {
    let mut spec = rooted("/srv/rootfs");
    spec.overlay = Some(PathBuf::from("/srv/scratch"));
    let found = planned(&spec);

    let mut mounts = vec![
        all_private(),
        Mount {
            source: Some("overlay".to_owned()),
            target: PathBuf::from("/srv/scratch/merged"),
            fstype: Some("overlay".to_owned()),
            flags: 0,
            data: Some(
                "lowerdir=/srv/rootfs,upperdir=/srv/scratch/upper,workdir=/srv/scratch/work"
                    .to_owned(),
            ),
            make: Make::Nothing,
        },
    ];
    mounts.extend(proc_and_dev("/srv/scratch/merged"));
    assert_eq!(
        found,
        Plan {
            dirs: paths(&[
                "/srv/scratch/upper",
                "/srv/scratch/work",
                "/srv/scratch/merged"
            ]),
            mounts,
            symlinks: dev_links("/srv/scratch/merged"),
            new_root: Some(PathBuf::from("/srv/scratch/merged")),
        }
    );
    assert!(
        found
            .mounts
            .iter()
            .all(|mount| mount.target != Path::new("/srv/rootfs")),
        "with an overlay nothing is mounted on the root filesystem itself"
    );
}

#[test]
fn a_bind_is_mounted_below_the_new_root() {
    let mut spec = rooted("/srv/rootfs");
    spec.binds = vec![bind("/home/me/data", "/mnt/data", false)];
    let found = planned(&spec);
    assert_eq!(found.mounts.len(), 12);
    assert_eq!(
        found.mounts[11],
        Mount {
            source: Some("/home/me/data".to_owned()),
            target: PathBuf::from("/srv/rootfs/mnt/data"),
            fstype: None,
            flags: MS_BIND | MS_REC,
            data: None,
            make: Make::Dir,
        }
    );
    assert_eq!(
        found.mounts[..11],
        planned(&rooted("/srv/rootfs")).mounts[..]
    );
}

#[test]
fn a_read_only_bind_takes_two_mounts() {
    let mut spec = rooted("/srv/rootfs");
    spec.binds = vec![bind("/usr", "/usr", true)];
    let found = planned(&spec);
    assert_eq!(found.mounts.len(), 13);
    assert_eq!(
        found.mounts[11],
        Mount {
            source: Some("/usr".to_owned()),
            target: PathBuf::from("/srv/rootfs/usr"),
            fstype: None,
            flags: MS_BIND | MS_REC,
            data: None,
            make: Make::Dir,
        },
        "the first mount makes the bind; the kernel ignores MS_RDONLY on it"
    );
    assert_eq!(found.mounts[11].flags & MS_RDONLY, 0);
    assert_eq!(
        found.mounts[12],
        bare(None, "/srv/rootfs/usr", MS_BIND | MS_REMOUNT | MS_RDONLY),
        "the second changes it to read-only"
    );
    assert_eq!(found.mounts[12].flags, 4096 | 32 | 1);
}

#[test]
fn binds_come_last_in_the_order_they_were_given() {
    let mut spec = rooted("/r");
    spec.overlay = Some(PathBuf::from("/s"));
    spec.binds = vec![
        bind("/usr", "/usr", true),
        bind("/data", "/data", false),
        bind("/lib", "/lib", true),
        bind("/data", "/usr/share/data", false),
    ];
    let found = planned(&spec);
    let tail: Vec<(Option<&str>, &Path, u64)> = found.mounts[11..]
        .iter()
        .map(|m| (m.source.as_deref(), m.target.as_path(), m.flags))
        .collect();
    let bound = MS_BIND | MS_REC;
    let read_only = MS_BIND | MS_REMOUNT | MS_RDONLY;
    assert_eq!(
        tail,
        [
            (Some("/usr"), Path::new("/s/merged/usr"), bound),
            (None, Path::new("/s/merged/usr"), read_only),
            (Some("/data"), Path::new("/s/merged/data"), bound),
            (Some("/lib"), Path::new("/s/merged/lib"), bound),
            (None, Path::new("/s/merged/lib"), read_only),
            (Some("/data"), Path::new("/s/merged/usr/share/data"), bound),
        ],
        "a bind inside an earlier bind only works in this order"
    );
}

#[test]
fn a_bind_onto_the_root_of_the_container_is_the_new_root_itself() {
    let mut spec = rooted("/r");
    spec.binds = vec![bind("/data", "/", false)];
    assert_eq!(planned(&spec).mounts[11].target, Path::new("/r"));
}

#[test]
fn the_rootfs_and_the_overlay_must_be_absolute() {
    assert_eq!(
        plan(&rooted("rootfs")),
        Err(PlanError::NotAbsolute(PathBuf::from("rootfs")))
    );
    assert_eq!(
        plan(&rooted("./rootfs")),
        Err(PlanError::NotAbsolute(PathBuf::from("./rootfs")))
    );
    let mut spec = rooted("/srv/rootfs");
    spec.overlay = Some(PathBuf::from("scratch"));
    assert_eq!(
        plan(&spec),
        Err(PlanError::NotAbsolute(PathBuf::from("scratch")))
    );
}

#[test]
fn an_overlay_refuses_a_rootfs_its_options_cannot_hold() {
    let mut spec = rooted("/srv/root,fs");
    assert!(plan(&spec).is_ok(), "a bind takes any path");
    spec.overlay = Some(PathBuf::from("/srv/scratch"));
    assert_eq!(
        plan(&spec),
        Err(PlanError::BadOverlayPath(PathBuf::from("/srv/root,fs")))
    );
    let mut spec = rooted("/srv/rootfs");
    spec.overlay = Some(PathBuf::from("/srv/a:b"));
    assert_eq!(
        plan(&spec),
        Err(PlanError::BadOverlayPath(PathBuf::from("/srv/a:b/upper")))
    );
}

#[test]
fn a_binds_source_must_be_absolute() {
    let mut spec = rooted("/r");
    spec.binds = vec![bind("/ok", "/ok", false), bind("data", "/data", false)];
    assert_eq!(
        plan(&spec),
        Err(PlanError::NotAbsolute(PathBuf::from("data")))
    );
}

#[test]
fn a_binds_target_must_be_absolute_and_stay_below_the_root() {
    for target in ["data", "./data", "/data/../../etc", "/..", "/a/b/..", ""] {
        let mut spec = rooted("/r");
        spec.binds = vec![bind("/data", target, true)];
        assert_eq!(
            plan(&spec),
            Err(PlanError::BadTarget(PathBuf::from(target))),
            "{target:?} must not be planned"
        );
    }
    // Dots inside a name are only a name.
    let mut spec = rooted("/r");
    spec.binds = vec![bind("/data", "/a..b/..c", false)];
    assert_eq!(planned(&spec).mounts[11].target, Path::new("/r/a..b/..c"));
}
