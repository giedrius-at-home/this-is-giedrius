//! Milestone 2: the namespace and the metadata server.
//! `cargo test --test m2_namespace`

mod common;

use std::collections::BTreeMap;

use mini_pfs::namespace::{MAX_NAME, ROOT};
use mini_pfs::{Attr, FsError, Kind, Layout, LayoutSpec, Mds, Msg, Namespace, Rng};

fn layout() -> Layout {
    Layout {
        spec: LayoutSpec::default(),
        targets: vec![0, 1, 2, 3],
    }
}

/// The namespace's paths, for comparing.
fn paths(ns: &Namespace) -> Vec<String> {
    ns.tree().into_iter().map(|(path, _, _)| path).collect()
}

#[test]
fn malformed_paths_are_invalid() {
    let mut ns = Namespace::new();
    ns.mkdir("/a").unwrap();
    let long = format!("/{}", "x".repeat(MAX_NAME + 1));
    for path in [
        "",
        "a",
        "a/b",
        "/a/",
        "//a",
        "/a//b",
        "/./a",
        "/a/..",
        "/a/./b",
        "/a\0b",
        long.as_str(),
    ] {
        assert_eq!(ns.lookup(path), Err(FsError::Invalid), "lookup {path:?}");
        assert_eq!(ns.mkdir(path), Err(FsError::Invalid), "mkdir {path:?}");
        assert_eq!(
            ns.create(path, layout()),
            Err(FsError::Invalid),
            "create {path:?}"
        );
    }
    // The longest name is allowed.
    let longest = format!("/{}", "x".repeat(MAX_NAME));
    assert!(ns.mkdir(&longest).is_ok(), "a name of {MAX_NAME} bytes");
}

#[test]
fn inodes_are_numbered_from_two_and_never_reused() {
    let mut ns = Namespace::new();
    assert_eq!(ns.lookup("/"), Ok(ROOT));
    assert_eq!(ns.mkdir("/data"), Ok(2));
    assert_eq!(ns.create("/data/shard-0", layout()), Ok(3));
    // Failures take no number.
    assert_eq!(ns.mkdir("/data"), Err(FsError::Exists));
    assert_eq!(ns.mkdir("/"), Err(FsError::Exists));
    assert_eq!(ns.create("/nowhere/x", layout()), Err(FsError::NotFound));
    assert_eq!(ns.create("/data/shard-0/x", layout()), Err(FsError::NotDir));
    assert_eq!(ns.mkdir("/logs"), Ok(4));
    ns.unlink("/data/shard-0").unwrap();
    assert_eq!(
        ns.create("/data/shard-0", layout()),
        Ok(5),
        "an unlinked inode's number is not used again"
    );
    assert_eq!(ns.lookup("/data/shard-0"), Ok(5));
    assert_eq!(ns.lookup("/data/none"), Err(FsError::NotFound));
    assert_eq!(ns.lookup("/data/shard-0/x"), Err(FsError::NotDir));
    let attr = ns.stat("/data/shard-0").unwrap();
    assert_eq!(
        attr,
        Attr {
            inode: 5,
            kind: Kind::File,
            size: 0,
            layout: Some(layout()),
        }
    );
    assert_eq!(ns.stat("/").unwrap().kind, Kind::Dir);
    assert_eq!(ns.attr(3), None);
}

#[test]
fn readdir_lists_names_in_byte_order() {
    let mut ns = Namespace::new();
    ns.mkdir("/d").unwrap();
    let names = ["b", "a", "B", "a.txt", "aa", "Ä", "10", "9", "a-b", "_"];
    for name in names {
        ns.create(&format!("/d/{name}"), layout()).unwrap();
    }
    let mut sorted: Vec<String> = names.iter().map(|n| (*n).to_owned()).collect();
    sorted.sort();
    assert_eq!(ns.readdir("/d").unwrap(), sorted);
    assert_eq!(
        ns.readdir("/d").unwrap()[..4],
        ["10", "9", "B", "_"],
        "byte order: digits, then capitals, then the underscore"
    );
    assert_eq!(ns.readdir("/").unwrap(), ["d"]);
    assert_eq!(ns.readdir("/d/a"), Err(FsError::NotDir));
    assert_eq!(ns.readdir("/e"), Err(FsError::NotFound));
}

#[test]
fn unlink_removes_files_and_empty_directories_only() {
    let mut ns = Namespace::new();
    ns.mkdir("/a").unwrap();
    ns.create("/a/f", layout()).unwrap();
    assert_eq!(ns.unlink("/a"), Err(FsError::NotEmpty));
    assert_eq!(ns.unlink("/"), Err(FsError::Invalid));
    assert_eq!(ns.unlink("/b"), Err(FsError::NotFound));
    assert_eq!(ns.unlink("/a/f/g"), Err(FsError::NotDir));
    assert_eq!(paths(&ns), ["/a", "/a/f"], "failed unlinks change nothing");
    ns.unlink("/a/f").unwrap();
    ns.unlink("/a").unwrap();
    assert!(ns.tree().is_empty());
}

/// A namespace with a few of everything:
/// /a, /a/b, /a/b/c (file), /a/d (empty dir), /e (file), /f (empty dir).
fn sample() -> Namespace {
    let mut ns = Namespace::new();
    ns.mkdir("/a").unwrap();
    ns.mkdir("/a/b").unwrap();
    ns.create("/a/b/c", layout()).unwrap();
    ns.mkdir("/a/d").unwrap();
    ns.create("/e", layout()).unwrap();
    ns.mkdir("/f").unwrap();
    ns
}

#[test]
fn rename_moves_and_replaces_as_posix_does() {
    let cases: [(&str, &str, &[&str]); 8] = [
        // A file to a new name, then into another directory.
        ("/e", "/g", &["/a", "/a/b", "/a/b/c", "/a/d", "/f", "/g"]),
        (
            "/e",
            "/f/e",
            &["/a", "/a/b", "/a/b/c", "/a/d", "/f", "/f/e"],
        ),
        // A file over a file replaces it.
        ("/e", "/a/b/c", &["/a", "/a/b", "/a/b/c", "/a/d", "/f"]),
        // A directory with its contents.
        (
            "/a/b",
            "/f/b",
            &["/a", "/a/d", "/e", "/f", "/f/b", "/f/b/c"],
        ),
        // A directory over an empty directory.
        ("/a/b", "/f", &["/a", "/a/d", "/e", "/f", "/f/c"]),
        ("/f", "/a/d", &["/a", "/a/b", "/a/b/c", "/a/d", "/e"]),
        ("/a", "/f", &["/e", "/f", "/f/b", "/f/b/c", "/f/d"]),
        // To itself: nothing changes, and it succeeds.
        (
            "/a/b",
            "/a/b",
            &["/a", "/a/b", "/a/b/c", "/a/d", "/e", "/f"],
        ),
    ];
    for (from, to, want) in cases {
        let mut ns = sample();
        let inode = ns.lookup(from).unwrap();
        assert_eq!(ns.rename(from, to), Ok(()), "rename {from} {to}");
        assert_eq!(paths(&ns), want, "after rename {from} {to}");
        assert_eq!(
            ns.lookup(to),
            Ok(inode),
            "rename {from} {to} keeps the inode"
        );
    }
    // The replaced file is gone, its inode with it.
    let mut ns = sample();
    let old = ns.lookup("/a/b/c").unwrap();
    ns.rename("/e", "/a/b/c").unwrap();
    assert_eq!(ns.attr(old), None, "the replaced file's inode is gone");
}

#[test]
fn a_failed_rename_changes_nothing() {
    let cases = [
        ("/a/b", "/f/x/y", FsError::NotFound), // the new parent is missing
        ("/a/x", "/g", FsError::NotFound),     // the source is missing
        ("/f", "/a", FsError::NotEmpty),       // a directory over one with entries
        ("/e", "/f", FsError::IsDir),          // a file over a directory
        ("/f", "/e", FsError::NotDir),         // a directory over a file
        ("/a", "/a/b/x", FsError::Invalid),    // a directory under itself
        ("/a", "/a/x", FsError::Invalid),      // ...one level down
        ("/a/b", "/a/b/c/x", FsError::NotDir), // through a file
        ("/", "/x", FsError::Invalid),         // the root
        ("/f", "/", FsError::Invalid),
        ("/e", "/e/x", FsError::NotDir),
    ];
    for (from, to, want) in cases {
        let mut ns = sample();
        let before = ns.tree();
        assert_eq!(ns.rename(from, to), Err(want), "rename {from} {to}");
        assert_eq!(
            ns.tree(),
            before,
            "rename {from} {to} failed but changed the namespace"
        );
        assert_eq!(
            ns.mkdir("/new"),
            Ok(8),
            "rename {from} {to} took an inode number"
        );
    }
}

#[test]
fn a_moved_directory_has_a_new_parent() {
    let mut ns = sample();
    ns.rename("/a/b", "/b").unwrap();
    // /b is no longer under /a, so /a may now move into /b...
    assert_eq!(
        ns.rename("/a", "/b/a"),
        Ok(()),
        "/b's parent is the root now, not /a"
    );
    // ...and /b may not move into /b/a.
    assert_eq!(ns.rename("/b", "/b/a/b"), Err(FsError::Invalid));
    assert_eq!(paths(&ns), ["/b", "/b/a", "/b/a/d", "/b/c", "/e", "/f"]);
}

/// An independent model: every path with its inode and kind.
#[derive(Clone, Default)]
struct Model {
    entries: BTreeMap<String, (u64, Kind)>,
    next: u64,
}

fn valid(path: &str) -> bool {
    let Some(rest) = path.strip_prefix('/') else {
        return false;
    };
    rest.is_empty()
        || rest.split('/').all(|n| {
            !n.is_empty() && n.len() <= MAX_NAME && !n.contains('\0') && n != "." && n != ".."
        })
}

fn parent_of(path: &str) -> &str {
    match path.rfind('/') {
        Some(0) => "/",
        Some(i) => &path[..i],
        None => "",
    }
}

impl Model {
    fn new() -> Model {
        Model {
            entries: BTreeMap::new(),
            next: 2,
        }
    }

    fn kind(&self, path: &str) -> Option<Kind> {
        if path == "/" {
            Some(Kind::Dir)
        } else {
            self.entries.get(path).map(|e| e.1)
        }
    }

    fn is_dir(&self, path: &str) -> bool {
        self.kind(path) == Some(Kind::Dir)
    }

    fn has_children(&self, path: &str) -> bool {
        let prefix = format!("{path}/");
        self.entries.keys().any(|k| k.starts_with(&prefix))
    }

    /// The error of walking to `path`, NotFound or NotDir, or its kind.
    fn walk(&self, path: &str) -> Result<Kind, FsError> {
        if !valid(path) {
            return Err(FsError::Invalid);
        }
        if path == "/" {
            return Ok(Kind::Dir);
        }
        let mut at = String::new();
        let names: Vec<&str> = path[1..].split('/').collect();
        for (i, name) in names.iter().enumerate() {
            at.push('/');
            at.push_str(name);
            match self.kind(&at) {
                None => return Err(FsError::NotFound),
                Some(Kind::File) if i + 1 < names.len() => return Err(FsError::NotDir),
                Some(kind) if i + 1 == names.len() => return Ok(kind),
                Some(_) => {}
            }
        }
        unreachable!()
    }

    fn lookup(&self, path: &str) -> Result<u64, FsError> {
        self.walk(path)?;
        Ok(if path == "/" {
            ROOT
        } else {
            self.entries[path].0
        })
    }

    fn add(&mut self, path: &str, kind: Kind) -> bool {
        if !valid(path) || path == "/" || !self.is_dir(parent_of(path)) || self.kind(path).is_some()
        {
            return false;
        }
        self.entries.insert(path.to_owned(), (self.next, kind));
        self.next += 1;
        true
    }

    fn unlink(&mut self, path: &str) -> bool {
        if !valid(path) || path == "/" || self.kind(path).is_none() || self.has_children(path) {
            return false;
        }
        self.entries.remove(path);
        true
    }

    fn rename(&mut self, from: &str, to: &str) -> bool {
        if !valid(from) || !valid(to) || from == "/" || to == "/" {
            return false;
        }
        let Some(kind) = self.kind(from) else {
            return false;
        };
        if !self.is_dir(parent_of(to)) {
            return false;
        }
        if from == to {
            return true;
        }
        if kind == Kind::Dir && to.starts_with(&format!("{from}/")) {
            return false;
        }
        match (self.kind(to), kind) {
            (None, _) => {}
            (Some(Kind::File), Kind::File) => {}
            (Some(Kind::Dir), Kind::Dir) if !self.has_children(to) => {}
            _ => return false,
        }
        self.entries.remove(to);
        let prefix = format!("{from}/");
        let moving: Vec<String> = self
            .entries
            .keys()
            .filter(|k| *k == from || k.starts_with(&prefix))
            .cloned()
            .collect();
        for old in moving {
            let entry = self.entries.remove(&old).unwrap();
            self.entries
                .insert(format!("{to}{}", &old[from.len()..]), entry);
        }
        true
    }

    fn tree(&self) -> Vec<(String, u64, Kind)> {
        self.entries
            .iter()
            .map(|(p, (i, k))| (p.clone(), *i, *k))
            .collect()
    }
}

fn random_path(rng: &mut Rng) -> String {
    match rng.below(20) {
        0 => "/".to_owned(),
        1 => "/a/".to_owned(),
        2 => "a/b".to_owned(),
        _ => {
            let depth = 1 + rng.below(3);
            (0..depth)
                .map(|_| format!("/{}", ["a", "b", "c"][rng.below(3) as usize]))
                .collect()
        }
    }
}

#[test]
fn random_sequences_agree_with_a_model() {
    for seed in 1..=8 {
        let mut rng = Rng::new(seed);
        let mut ns = Namespace::new();
        let mut model = Model::new();
        for step in 0..400 {
            let (p, q) = (random_path(&mut rng), random_path(&mut rng));
            let what = match rng.below(6) {
                0 => {
                    let ok = model.add(&p, Kind::Dir);
                    assert_eq!(
                        ns.mkdir(&p).is_ok(),
                        ok,
                        "seed {seed}, step {step}: mkdir {p}"
                    );
                    format!("mkdir {p}")
                }
                1 => {
                    let ok = model.add(&p, Kind::File);
                    assert_eq!(
                        ns.create(&p, layout()).is_ok(),
                        ok,
                        "seed {seed}, step {step}: create {p}"
                    );
                    format!("create {p}")
                }
                2 => {
                    let ok = model.unlink(&p);
                    assert_eq!(
                        ns.unlink(&p).is_ok(),
                        ok,
                        "seed {seed}, step {step}: unlink {p}"
                    );
                    format!("unlink {p}")
                }
                3 => {
                    let ok = model.rename(&p, &q);
                    assert_eq!(
                        ns.rename(&p, &q).is_ok(),
                        ok,
                        "seed {seed}, step {step}: rename {p} {q}"
                    );
                    format!("rename {p} {q}")
                }
                4 => {
                    assert_eq!(
                        ns.lookup(&p),
                        model.lookup(&p),
                        "seed {seed}, step {step}: lookup {p}"
                    );
                    format!("lookup {p}")
                }
                _ => {
                    let want = model.walk(&p).and_then(|kind| {
                        if kind == Kind::File {
                            return Err(FsError::NotDir);
                        }
                        let prefix = if p == "/" {
                            "/".to_owned()
                        } else {
                            format!("{p}/")
                        };
                        Ok(model
                            .entries
                            .keys()
                            .filter_map(|k| {
                                k.strip_prefix(&prefix).filter(|rest| !rest.contains('/'))
                            })
                            .map(str::to_owned)
                            .collect::<Vec<_>>())
                    });
                    assert_eq!(
                        ns.readdir(&p),
                        want,
                        "seed {seed}, step {step}: readdir {p}"
                    );
                    format!("readdir {p}")
                }
            };
            assert_eq!(
                ns.tree(),
                model.tree(),
                "seed {seed}, step {step}: the trees differ after {what}"
            );
        }
    }
}

#[test]
fn the_metadata_server_answers_in_messages() {
    let mut mds = Mds::new(8);
    let create = |mds: &mut Mds, path: &str, spec: LayoutSpec| {
        mds.handle(Msg::Create {
            path: path.to_owned(),
            spec,
        })
    };
    let targets = |msg: Msg| match msg {
        Msg::Attr(Attr {
            layout: Some(l), ..
        }) => l.targets,
        other => panic!("expected an Attr with a layout, got {other:?}"),
    };
    assert!(matches!(
        mds.handle(Msg::Mkdir {
            path: "/d".to_owned()
        }),
        Msg::Attr(Attr {
            inode: 2,
            kind: Kind::Dir,
            ..
        })
    ));
    // Round robin over the eight targets, moving on by each layout's width.
    assert_eq!(
        targets(create(&mut mds, "/d/1", LayoutSpec::default())),
        [0, 1, 2, 3]
    );
    assert_eq!(
        targets(create(&mut mds, "/d/2", LayoutSpec::mirrored(1 << 20, 3))),
        [4, 5, 6, 7, 0, 1]
    );
    // Failures move nothing.
    assert_eq!(
        create(&mut mds, "/d/1", LayoutSpec::default()),
        Msg::Error(FsError::Exists)
    );
    assert_eq!(
        create(&mut mds, "/d/3", LayoutSpec::striped(1 << 20, 9)),
        Msg::Error(FsError::Invalid),
        "nine objects on eight targets"
    );
    assert_eq!(
        targets(create(&mut mds, "/d/3", LayoutSpec::erasure(1 << 20, 4, 2))),
        [2, 3, 4, 5, 6, 7]
    );
    assert_eq!(
        targets(create(&mut mds, "/d/4", LayoutSpec::striped(1 << 20, 1))),
        [0]
    );

    assert_eq!(
        mds.handle(Msg::Readdir {
            path: "/d".to_owned()
        }),
        Msg::Names(vec!["1".into(), "2".into(), "3".into(), "4".into()])
    );
    let inode = match mds.handle(Msg::Lookup {
        path: "/d/1".to_owned(),
    }) {
        Msg::Attr(attr) => attr.inode,
        other => panic!("lookup: {other:?}"),
    };
    // Sizes only grow.
    assert_eq!(mds.handle(Msg::SetSize { inode, size: 500 }), Msg::Ok);
    assert_eq!(mds.handle(Msg::SetSize { inode, size: 100 }), Msg::Ok);
    assert_eq!(mds.namespace().attr(inode).unwrap().size, 500);
    assert_eq!(
        mds.handle(Msg::SetSize { inode: 99, size: 1 }),
        Msg::Error(FsError::NotFound)
    );
    assert_eq!(
        mds.handle(Msg::SetSize { inode: 2, size: 1 }),
        Msg::Error(FsError::IsDir)
    );
    // The files on a target, in inode order.
    match mds.handle(Msg::FilesOn { target: 1 }) {
        Msg::Files(files) => {
            let inodes: Vec<u64> = files.iter().map(|a| a.inode).collect();
            assert_eq!(inodes, [3, 4], "files with an object on target 1");
        }
        other => panic!("fileson: {other:?}"),
    }
    assert_eq!(
        mds.handle(Msg::Rename {
            from: "/d/4".to_owned(),
            to: "/d/1".to_owned(),
        }),
        Msg::Ok
    );
    assert_eq!(
        mds.handle(Msg::Unlink {
            path: "/d".to_owned()
        }),
        Msg::Error(FsError::NotEmpty)
    );
    assert_eq!(
        mds.handle(Msg::Unlink {
            path: "/d/1".to_owned()
        }),
        Msg::Ok
    );
    // What is not for a metadata server.
    assert_eq!(
        mds.handle(Msg::ObjectSize {
            inode: 3,
            object: 0
        }),
        Msg::Error(FsError::Invalid)
    );
    assert_eq!(mds.handle(Msg::Ok), Msg::Error(FsError::Invalid));
}

#[test]
fn a_directory_never_moves_under_itself_at_any_depth() {
    let mut ns = sample();
    ns.mkdir("/a/d/e").unwrap();
    let before = ns.tree();
    assert_eq!(ns.rename("/a", "/a/d/e/x"), Err(FsError::Invalid));
    assert_eq!(ns.tree(), before);
}
