//! Milestone 1: the object store.
//!
//! Run with `cargo test --test m1_store`.
//!
//! `Local` must keep every promise of the `Store` trait: whole objects,
//! listings in order, and a create-if-absent of which exactly one of any
//! number of racers wins. The last test sets it beside `Memory`, the store
//! the starter gives, and asks the two to answer every request alike.

mod common;

use std::collections::BTreeSet;
use std::fs;
use std::io::ErrorKind;
use std::sync::{Arc, Barrier};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use common::{Rng, TempDir};
use table_log::{Local, ManualClock, Memory, ObjectMeta, Store};

fn local(dir: &TempDir) -> Local {
    Local::new(dir.path().join("table")).expect("a store on a new folder")
}

fn paths(listed: &[ObjectMeta]) -> Vec<&str> {
    listed.iter().map(|o| o.path.as_str()).collect()
}

#[test]
fn a_put_is_got_back_whole() {
    let dir = TempDir::new("put");
    let store = local(&dir);
    assert!(store.root().is_dir(), "the store makes its folder");
    store.put("a.json", b"{}\n").unwrap();
    store
        .put("dt=2026-12-08/part-1.jsonl", b"{\"trip_id\":1}\n")
        .unwrap();
    store.put("empty", b"").unwrap();
    assert_eq!(store.get("a.json").unwrap(), b"{}\n");
    assert_eq!(
        store.get("dt=2026-12-08/part-1.jsonl").unwrap(),
        b"{\"trip_id\":1}\n"
    );
    assert_eq!(store.get("empty").unwrap(), b"");
    // The object is the file of that name under the root.
    assert_eq!(
        fs::read(store.root().join("dt=2026-12-08/part-1.jsonl")).unwrap(),
        b"{\"trip_id\":1}\n"
    );
}

#[test]
fn a_missing_object_is_not_found() {
    let dir = TempDir::new("missing");
    let store = local(&dir);
    assert_eq!(
        store.get("nothing").unwrap_err().kind(),
        ErrorKind::NotFound
    );
    assert_eq!(
        store.get("no/such/folder").unwrap_err().kind(),
        ErrorKind::NotFound
    );
    assert_eq!(
        store.delete("nothing").unwrap_err().kind(),
        ErrorKind::NotFound
    );
}

#[test]
fn a_put_replaces_and_a_put_if_absent_does_not() {
    let dir = TempDir::new("replace");
    let store = local(&dir);
    store.put("p", b"first").unwrap();
    store.put("p", b"second, longer").unwrap();
    assert_eq!(store.get("p").unwrap(), b"second, longer");

    store
        .put_if_absent("_delta_log/00000000000000000000.json", b"mine")
        .unwrap();
    let lost = store
        .put_if_absent("_delta_log/00000000000000000000.json", b"yours")
        .expect_err("the name is taken");
    assert_eq!(lost.kind(), ErrorKind::AlreadyExists);
    assert_eq!(
        store.get("_delta_log/00000000000000000000.json").unwrap(),
        b"mine",
        "the object that was there stays as it was"
    );
    // Over a name a put made, too.
    assert_eq!(
        store.put_if_absent("p", b"x").unwrap_err().kind(),
        ErrorKind::AlreadyExists
    );
}

#[test]
fn a_listing_is_every_object_under_the_prefix_in_order() {
    let dir = TempDir::new("list");
    let store = local(&dir);
    for path in [
        "_delta_log/00000000000000000010.json",
        "_delta_log/00000000000000000002.json",
        "_delta_log/00000000000000000010.checkpoint.json",
        "_delta_log/_last_checkpoint",
        "dt=2026-12-08/part-b.jsonl",
        "dt=2026-12-08/part-a.jsonl",
        "dt=2026-12-07/deep/er/part-c.jsonl",
        "_delta_logs",
    ] {
        store.put(path, path.as_bytes()).unwrap();
    }
    let all = store.list("", None).unwrap();
    assert_eq!(
        paths(&all),
        [
            "_delta_log/00000000000000000002.json",
            "_delta_log/00000000000000000010.checkpoint.json",
            "_delta_log/00000000000000000010.json",
            "_delta_log/_last_checkpoint",
            "_delta_logs",
            "dt=2026-12-07/deep/er/part-c.jsonl",
            "dt=2026-12-08/part-a.jsonl",
            "dt=2026-12-08/part-b.jsonl",
        ],
        "every object at any depth, sorted by path"
    );
    for object in &all {
        assert_eq!(object.size, object.path.len() as u64, "{}", object.path);
    }
    assert_eq!(
        paths(&store.list("_delta_log/", None).unwrap()),
        [
            "_delta_log/00000000000000000002.json",
            "_delta_log/00000000000000000010.checkpoint.json",
            "_delta_log/00000000000000000010.json",
            "_delta_log/_last_checkpoint",
        ]
    );
    // A prefix is a prefix of the path, not a folder.
    assert_eq!(
        paths(&store.list("_delta_log/0000000000000000001", None).unwrap()),
        [
            "_delta_log/00000000000000000010.checkpoint.json",
            "_delta_log/00000000000000000010.json",
        ]
    );
    assert_eq!(store.list("_delta_log", None).unwrap().len(), 5);
    assert_eq!(
        paths(&store.list("dt=2026-12-0", None).unwrap()),
        [
            "dt=2026-12-07/deep/er/part-c.jsonl",
            "dt=2026-12-08/part-a.jsonl",
            "dt=2026-12-08/part-b.jsonl",
        ]
    );
    // After a name, strictly.
    assert_eq!(
        paths(
            &store
                .list(
                    "_delta_log/",
                    Some("_delta_log/00000000000000000010.checkpoint.json")
                )
                .unwrap()
        ),
        [
            "_delta_log/00000000000000000010.json",
            "_delta_log/_last_checkpoint",
        ]
    );
    assert_eq!(
        paths(
            &store
                .list("_delta_log/", Some("_delta_log/00000000000000000010"))
                .unwrap()
        ),
        [
            "_delta_log/00000000000000000010.checkpoint.json",
            "_delta_log/00000000000000000010.json",
            "_delta_log/_last_checkpoint",
        ],
        "a start that is no object's name"
    );
    assert!(store.list("nothing/", None).unwrap().is_empty());
    assert!(store.list("dt=2026-12-09/", None).unwrap().is_empty());
}

#[test]
fn a_delete_removes_the_object_and_only_it() {
    let dir = TempDir::new("delete");
    let store = local(&dir);
    store.put("dt=1/a", b"a").unwrap();
    store.put("dt=1/b", b"b").unwrap();
    store.delete("dt=1/a").unwrap();
    assert_eq!(store.get("dt=1/a").unwrap_err().kind(), ErrorKind::NotFound);
    assert_eq!(paths(&store.list("", None).unwrap()), ["dt=1/b"]);
    assert_eq!(
        store.delete("dt=1/a").unwrap_err().kind(),
        ErrorKind::NotFound
    );
    // A deleted name is free again.
    store.put_if_absent("dt=1/a", b"again").unwrap();
    assert_eq!(store.get("dt=1/a").unwrap(), b"again");
}

#[test]
fn the_temporary_files_never_show_and_never_stay() {
    let dir = TempDir::new("tmp");
    let store = local(&dir);
    for i in 0..20 {
        store.put(&format!("p/{i}"), b"data").unwrap();
        let _ = store.put_if_absent("taken", b"data");
    }
    let listed = store.list("", None).unwrap();
    assert_eq!(listed.len(), 21, "{:?}", paths(&listed));
    assert!(
        listed.iter().all(|o| !o.path.starts_with(".tmp")),
        "a listing shows the store's own folder"
    );
    // Neither a put nor a put that lost leaves a temporary file behind.
    let left: Vec<_> = fs::read_dir(store.root().join(".tmp"))
        .map(|entries| entries.filter_map(Result::ok).collect())
        .unwrap_or_default();
    assert!(left.is_empty(), "{} temporary files left", left.len());
}

#[test]
fn the_listing_says_when_an_object_was_written() {
    let dir = TempDir::new("mtime");
    let store = local(&dir);
    let now = || {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64
    };
    let before = now();
    store.put("a", b"x").unwrap();
    let after = now();
    let listed = store.list("", None).unwrap();
    // A file system keeps times to its own precision: allow two seconds.
    assert!(
        listed[0].modified_ms >= before - 2_000 && listed[0].modified_ms <= after + 2_000,
        "written between {before} and {after}, listed as {}",
        listed[0].modified_ms
    );
}

#[test]
fn of_many_racing_creates_exactly_one_wins_each_name() {
    let dir = TempDir::new("race");
    let store = Arc::new(local(&dir));
    const THREADS: usize = 8;
    const NAMES: usize = 40;
    let start = Arc::new(Barrier::new(THREADS));
    let handles: Vec<_> = (0..THREADS)
        .map(|t| {
            let store = store.clone();
            let start = start.clone();
            thread::spawn(move || {
                start.wait();
                let mut won = Vec::new();
                for n in 0..NAMES {
                    let name = format!("_delta_log/{n:020}.json");
                    // Each racer's bytes say who it is, and are long enough
                    // that a write takes more than one step.
                    let data = format!("{t}\n").repeat(5_000);
                    match store.put_if_absent(&name, data.as_bytes()) {
                        Ok(()) => won.push(n),
                        Err(e) => assert_eq!(e.kind(), ErrorKind::AlreadyExists, "{e}"),
                    }
                }
                (t, won)
            })
        })
        .collect();
    let mut winner = vec![None; NAMES];
    for handle in handles {
        let (t, won) = handle.join().expect("a racer");
        for n in won {
            assert!(winner[n].is_none(), "two racers won {n}");
            winner[n] = Some(t);
        }
    }
    for (n, t) in winner.iter().enumerate() {
        let t = t.unwrap_or_else(|| panic!("nobody won {n}"));
        let got = store.get(&format!("_delta_log/{n:020}.json")).unwrap();
        assert_eq!(
            got,
            format!("{t}\n").repeat(5_000).as_bytes(),
            "the object {n} is its winner's, whole"
        );
    }
}

#[test]
fn local_answers_every_request_as_memory_does() {
    let dir = TempDir::new("alike");
    let local = local(&dir);
    let memory = Memory::new(Arc::new(ManualClock::new(0)));
    let stores: [&dyn Store; 2] = [&local, &memory];
    let mut rng = Rng::new(7);
    let names = [
        "a",
        "b/c",
        "b/d",
        "_delta_log/00000000000000000001.json",
        "_delta_log/00000000000000000002.json",
        "dt=x/p",
    ];
    for step in 0..400 {
        let name = names[rng.below(names.len() as u64) as usize];
        let data = format!("{step}").into_bytes();
        let prefix = ["", "b/", "_delta_log/", "d", "zz"][rng.below(5) as usize];
        let after = [None, Some("a"), Some("b/c"), Some("_delta_log/0")][rng.below(4) as usize];
        let choice = rng.below(5);
        let answers: Vec<String> = stores
            .iter()
            .map(|store| match choice {
                0 => format!("{:?}", store.get(name).map_err(|e| e.kind())),
                1 => format!("{:?}", store.put(name, &data).map_err(|e| e.kind())),
                2 => format!(
                    "{:?}",
                    store.put_if_absent(name, &data).map_err(|e| e.kind())
                ),
                3 => format!(
                    "{:?}",
                    store
                        .list(prefix, after)
                        .map(|l| l.into_iter().map(|o| (o.path, o.size)).collect::<Vec<_>>())
                        .map_err(|e| e.kind())
                ),
                _ => format!("{:?}", store.delete(name).map_err(|e| e.kind())),
            })
            .collect();
        assert_eq!(answers[0], answers[1], "step {step}: Local, then Memory");
    }
    let listed: BTreeSet<_> = local
        .list("", None)
        .unwrap()
        .into_iter()
        .map(|o| o.path)
        .collect();
    assert_eq!(listed, memory.paths().into_iter().collect());
}
