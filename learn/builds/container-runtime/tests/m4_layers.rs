//! Milestone 4: layers unpacked into a root filesystem, with whiteouts.
//!
//! Run with `cargo test --test m4_layers`.

mod common;

use std::fs;
use std::os::unix::fs::{MetadataExt, symlink};
use std::path::Path;

use common::{Scratch, code, err, exists, mode, run_box, text};
use container_runtime::layer::{
    LayerError, Member, OPAQUE_WHITEOUT, WHITEOUT_PREFIX, apply_layer, classify, clean_path, unpack,
};
use container_runtime::tar::{Entry, Kind, TarError, write_archive};

/// A scratch directory with an empty `root` in it.
fn fresh(name: &str) -> (Scratch, std::path::PathBuf) {
    let scratch = Scratch::new(name);
    let root = scratch.join("root");
    fs::create_dir(&root).unwrap();
    (scratch, root)
}

/// Apply a layer that must be accepted.
fn apply(root: &Path, entries: &[Entry]) {
    apply_layer(root, entries).unwrap_or_else(|e| panic!("the layer should apply, but: {e}"));
}

/// The names in a directory, sorted.
fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{} should be a directory: {e}", dir.display()))
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn whiteout(path: &str) -> Entry {
    Entry::file(path, 0o600, b"")
}

// Paths.

#[test]
fn a_clean_path_is_relative_and_plain() {
    assert_eq!(clean_path("etc/passwd").as_deref(), Some("etc/passwd"));
    assert_eq!(clean_path("./etc/passwd").as_deref(), Some("etc/passwd"));
    assert_eq!(clean_path("etc/").as_deref(), Some("etc"));
    assert_eq!(
        clean_path("./etc//./passwd/").as_deref(),
        Some("etc/passwd")
    );
    assert_eq!(clean_path("a").as_deref(), Some("a"));
    assert_eq!(
        clean_path("..a/b..").as_deref(),
        Some("..a/b.."),
        "dots in a name"
    );
    assert_eq!(clean_path("...").as_deref(), Some("..."));
}

#[test]
fn the_root_cleans_to_the_empty_path() {
    for root in ["", ".", "./", "./.", ".//"] {
        assert_eq!(
            clean_path(root).as_deref(),
            Some(""),
            "{root:?} is the root"
        );
    }
}

#[test]
fn a_path_that_leaves_the_root_is_refused() {
    for path in [
        "/etc/passwd",
        "/",
        "..",
        "../x",
        "a/../b",
        "a/..",
        "./../x",
        "a/b/../../../x",
        "//etc",
    ] {
        assert_eq!(clean_path(path), None, "{path:?} must be refused");
    }
}

#[test]
fn a_member_is_sorted_out_by_its_last_name() {
    assert_eq!(WHITEOUT_PREFIX, ".wh.");
    assert_eq!(OPAQUE_WHITEOUT, ".wh..wh..opq");
    let plain = |path: &str| Some(Member::Plain(path.to_owned()));
    let remove = |path: &str| Some(Member::Remove(path.to_owned()));
    let opaque = |path: &str| Some(Member::Opaque(path.to_owned()));

    assert_eq!(classify("./"), Some(Member::Root));
    assert_eq!(classify("."), Some(Member::Root));
    assert_eq!(classify("etc/passwd"), plain("etc/passwd"));
    assert_eq!(classify("./etc/"), plain("etc"), "the path inside is clean");

    assert_eq!(classify("etc/.wh.passwd"), remove("etc/passwd"));
    assert_eq!(classify(".wh.tmp"), remove("tmp"));
    assert_eq!(classify("./a/b/.wh.c/"), remove("a/b/c"));
    assert_eq!(classify("a/.wh..hidden"), remove("a/.hidden"));

    assert_eq!(classify("var/cache/.wh..wh..opq"), opaque("var/cache"));
    assert_eq!(classify(".wh..wh..opq"), opaque(""));
    assert_eq!(classify("./.wh..wh..opq"), opaque(""));
}

#[test]
fn only_the_last_name_makes_a_whiteout() {
    assert_eq!(
        classify(".wh.dir/file"),
        Some(Member::Plain(".wh.dir/file".to_owned()))
    );
    assert_eq!(
        classify("a/x.wh.y"),
        Some(Member::Plain("a/x.wh.y".to_owned())),
        "the name must start with the prefix"
    );
    assert_eq!(
        classify("a/.wh"),
        Some(Member::Plain("a/.wh".to_owned())),
        "the prefix ends with a dot"
    );
    assert_eq!(
        classify("a/.wh..wh..opq.bak"),
        Some(Member::Remove("a/.wh..opq.bak".to_owned())),
        "only the exact name is the opaque whiteout"
    );
}

#[test]
fn an_unsafe_member_is_not_sorted_at_all() {
    assert_eq!(classify("/etc/.wh.passwd"), None);
    assert_eq!(classify("../.wh.x"), None);
    assert_eq!(classify("a/../.wh..wh..opq"), None);
    assert_eq!(classify("a/.wh."), None, "a whiteout of nothing");
    assert_eq!(classify(".wh."), None);
}

// One layer.

#[test]
fn a_layer_creates_what_it_lists() {
    let (_scratch, root) = fresh("m4-create");
    apply(
        &root,
        &[
            Entry::dir("etc", 0o755),
            Entry::file("etc/hostname", 0o644, b"box\n"),
            Entry::dir("bin", 0o755),
            Entry::file("bin/tool", 0o755, b"#!/bin/sh\necho tool\n"),
            Entry::symlink("bin/sh", "tool"),
            Entry::hardlink("bin/also", "bin/tool"),
            Entry::file("empty", 0o600, b""),
        ],
    );
    assert_eq!(names(&root), ["bin", "empty", "etc"]);
    assert_eq!(text(&root.join("etc/hostname")), "box\n");
    assert_eq!(mode(&root.join("etc/hostname")), 0o644);
    assert_eq!(mode(&root.join("bin/tool")), 0o755);
    assert_eq!(mode(&root.join("empty")), 0o600);
    assert_eq!(fs::read(root.join("empty")).unwrap(), b"");
    assert_eq!(
        fs::read_link(root.join("bin/sh")).unwrap(),
        Path::new("tool")
    );

    let tool = fs::metadata(root.join("bin/tool")).unwrap();
    let also = fs::metadata(root.join("bin/also")).unwrap();
    assert_eq!(tool.ino(), also.ino(), "a hard link is the same inode");
    assert_eq!(tool.nlink(), 2);
}

#[test]
fn paths_are_cleaned_before_they_are_used() {
    let (_scratch, root) = fresh("m4-clean");
    apply(
        &root,
        &[
            Entry::dir("./", 0o755),
            Entry::dir("./etc/", 0o755),
            Entry::file("./etc//hostname", 0o644, b"box\n"),
            Entry::hardlink("./etc/twin", "./etc/hostname"),
        ],
    );
    assert_eq!(names(&root), ["etc"]);
    assert_eq!(names(&root.join("etc")), ["hostname", "twin"]);
    assert_eq!(text(&root.join("etc/twin")), "box\n");
}

#[test]
fn the_roots_own_entry_changes_nothing() {
    let (_scratch, root) = fresh("m4-root");
    let before = mode(&root);
    apply(
        &root,
        &[Entry::dir("./", 0o700), Entry::file("f", 0o644, b"x")],
    );
    assert_eq!(
        mode(&root),
        before,
        "the root keeps the mode it was made with"
    );
    assert_eq!(names(&root), ["f"]);
}

#[test]
fn missing_directories_above_a_member_are_made() {
    let (_scratch, root) = fresh("m4-parents");
    apply(
        &root,
        &[
            Entry::file("a/b/c/file", 0o644, b"deep"),
            Entry::symlink("x/y/link", "../../a"),
            Entry::dir("p/q/r", 0o750),
        ],
    );
    assert_eq!(text(&root.join("a/b/c/file")), "deep");
    assert!(exists(&root.join("x/y/link")));
    assert!(root.join("p/q/r").is_dir());
    assert_eq!(mode(&root.join("p/q/r")), 0o750);
}

#[test]
fn a_file_gets_exactly_its_mode() {
    let (_scratch, root) = fresh("m4-modes");
    // With the usual umask of 022 a file made with mode 666 comes out
    // as 644. The archive's mode is what counts.
    apply(
        &root,
        &[
            Entry::file("open", 0o666, b""),
            Entry::file("group", 0o664, b""),
            Entry::file("secret", 0o400, b"s"),
            Entry::file("setuid", 0o4755, b""),
            Entry::dir("shared", 0o1777),
            Entry::dir("group-dir", 0o775),
        ],
    );
    assert_eq!(mode(&root.join("open")), 0o666);
    assert_eq!(mode(&root.join("group")), 0o664);
    assert_eq!(mode(&root.join("secret")), 0o400);
    assert_eq!(
        text(&root.join("secret")),
        "s",
        "written before it was made read-only"
    );
    assert_eq!(mode(&root.join("setuid")), 0o4755);
    assert_eq!(mode(&root.join("shared")), 0o1777);
    assert_eq!(mode(&root.join("group-dir")), 0o775);
}

#[test]
fn a_directory_without_write_permission_is_still_filled() {
    let (_scratch, root) = fresh("m4-readonly-dir");
    // As an archive lists them: the directory first, then what is in
    // it. Setting the directory's mode at once would lock the files
    // out (for anyone but root).
    apply(
        &root,
        &[
            Entry::dir("ro", 0o555),
            Entry::file("ro/file", 0o444, b"kept"),
            Entry::dir("ro/sub", 0o500),
            Entry::file("ro/sub/inner", 0o400, b"inner"),
        ],
    );
    assert_eq!(mode(&root.join("ro")), 0o555);
    assert_eq!(mode(&root.join("ro/sub")), 0o500);
    assert_eq!(text(&root.join("ro/file")), "kept");
    assert_eq!(text(&root.join("ro/sub/inner")), "inner");
}

#[test]
fn a_symbolic_links_target_is_stored_not_checked() {
    let (_scratch, root) = fresh("m4-link-targets");
    // These point outside the root when seen from the host, and at
    // sensible places when seen from inside the container.
    apply(
        &root,
        &[
            Entry::symlink("absolute", "/usr/bin/env"),
            Entry::symlink("upwards", "../../../etc"),
            Entry::symlink("dangling", "nothing/here"),
        ],
    );
    assert_eq!(
        fs::read_link(root.join("absolute")).unwrap(),
        Path::new("/usr/bin/env")
    );
    assert_eq!(
        fs::read_link(root.join("upwards")).unwrap(),
        Path::new("../../../etc")
    );
    assert_eq!(
        fs::read_link(root.join("dangling")).unwrap(),
        Path::new("nothing/here")
    );
}

// Layer upon layer.

#[test]
fn a_later_layer_replaces_a_file() {
    let (_scratch, root) = fresh("m4-replace");
    apply(
        &root,
        &[Entry::file("etc/motd", 0o644, b"a long first message\n")],
    );
    apply(&root, &[Entry::file("etc/motd", 0o600, b"short\n")]);
    assert_eq!(text(&root.join("etc/motd")), "short\n");
    assert_eq!(mode(&root.join("etc/motd")), 0o600);
}

#[test]
fn replacing_one_name_of_a_file_leaves_its_other_name_alone() {
    let (_scratch, root) = fresh("m4-unshare");
    apply(
        &root,
        &[
            Entry::file("a", 0o644, b"original"),
            Entry::hardlink("b", "a"),
        ],
    );
    apply(&root, &[Entry::file("b", 0o644, b"changed")]);
    assert_eq!(text(&root.join("b")), "changed");
    assert_eq!(
        text(&root.join("a")),
        "original",
        "the old path is removed and made anew, not written through"
    );
}

#[test]
fn a_directory_over_a_directory_keeps_what_is_in_it() {
    let (_scratch, root) = fresh("m4-merge");
    apply(
        &root,
        &[
            Entry::dir("etc", 0o755),
            Entry::file("etc/old", 0o644, b"old"),
        ],
    );
    apply(
        &root,
        &[
            Entry::dir("etc", 0o700),
            Entry::file("etc/new", 0o644, b"new"),
        ],
    );
    assert_eq!(names(&root.join("etc")), ["new", "old"]);
    assert_eq!(mode(&root.join("etc")), 0o700, "but it takes the new mode");
}

#[test]
fn a_member_of_another_kind_replaces_what_was_there() {
    let (_scratch, root) = fresh("m4-kinds");
    apply(
        &root,
        &[
            Entry::dir("was-dir", 0o755),
            Entry::file("was-dir/inner/deep", 0o644, b"x"),
            Entry::file("was-file", 0o644, b"x"),
            Entry::symlink("was-link", "was-file"),
            Entry::dir("dir-to-link", 0o755),
            Entry::file("dir-to-link/f", 0o644, b"x"),
        ],
    );
    apply(
        &root,
        &[
            Entry::file("was-dir", 0o644, b"now a file"),
            Entry::dir("was-file", 0o755),
            Entry::file("was-file/child", 0o644, b"c"),
            Entry::dir("was-link", 0o755),
            Entry::symlink("dir-to-link", "was-file"),
        ],
    );
    assert_eq!(text(&root.join("was-dir")), "now a file");
    assert!(root.join("was-file").is_dir());
    assert_eq!(text(&root.join("was-file/child")), "c");
    let was_link = fs::symlink_metadata(root.join("was-link")).unwrap();
    assert!(was_link.is_dir(), "the link was replaced, not followed");
    assert_eq!(
        names(&root.join("was-file")),
        ["child"],
        "nothing was made through the old link"
    );
    assert_eq!(
        fs::read_link(root.join("dir-to-link")).unwrap(),
        Path::new("was-file")
    );
}

#[test]
fn a_whiteout_removes_a_file_of_a_lower_layer() {
    let (_scratch, root) = fresh("m4-whiteout");
    apply(
        &root,
        &[
            Entry::file("etc/keep", 0o644, b"k"),
            Entry::file("etc/drop", 0o644, b"d"),
            Entry::symlink("etc/drop-link", "keep"),
        ],
    );
    apply(
        &root,
        &[whiteout("etc/.wh.drop"), whiteout("etc/.wh.drop-link")],
    );
    assert_eq!(
        names(&root.join("etc")),
        ["keep"],
        "and no whiteout file is left"
    );
    assert_eq!(
        text(&root.join("etc/keep")),
        "k",
        "removing a link leaves its target"
    );
}

#[test]
fn a_whiteout_removes_a_whole_directory() {
    let (_scratch, root) = fresh("m4-whiteout-dir");
    apply(
        &root,
        &[
            Entry::file("var/cache/a/b/c", 0o644, b"x"),
            Entry::file("var/cache/d", 0o644, b"x"),
            Entry::file("var/log/keep", 0o644, b"x"),
        ],
    );
    apply(&root, &[whiteout("var/.wh.cache")]);
    assert_eq!(names(&root.join("var")), ["log"]);
}

#[test]
fn a_whiteout_of_nothing_is_not_an_error() {
    let (_scratch, root) = fresh("m4-whiteout-none");
    apply(&root, &[Entry::file("a", 0o644, b"x")]);
    apply(
        &root,
        &[
            whiteout(".wh.never-there"),
            whiteout("no/such/dir/.wh.file"),
            whiteout("no/such/dir/.wh..wh..opq"),
            whiteout("a/.wh..wh..opq"),
        ],
    );
    assert_eq!(names(&root), ["a"], "and nothing was made for them either");
    assert_eq!(
        text(&root.join("a")),
        "x",
        "an opaque whiteout in a file does nothing"
    );
}

#[test]
fn a_whiteout_does_not_touch_its_own_layer() {
    // The same members in both orders: where the whiteout sits in the
    // archive must not matter.
    let lower = [Entry::file("app/config", 0o644, b"old")];
    let fresh_file = Entry::file("app/config", 0o600, b"new");
    let gone = whiteout("app/.wh.config");
    for (name, upper) in [
        ("m4-own-first", [gone.clone(), fresh_file.clone()]),
        ("m4-own-last", [fresh_file.clone(), gone.clone()]),
    ] {
        let (_scratch, root) = fresh(name);
        apply(&root, &lower);
        apply(&root, &upper);
        assert_eq!(
            text(&root.join("app/config")),
            "new",
            "{name}: the layer's own file stays"
        );
        assert_eq!(names(&root.join("app")), ["config"]);
    }
}

#[test]
fn an_opaque_whiteout_empties_a_directory_of_the_lower_layers() {
    let (_scratch, root) = fresh("m4-opaque");
    apply(
        &root,
        &[
            Entry::dir("data", 0o750),
            Entry::file("data/old-1", 0o644, b"x"),
            Entry::file("data/sub/old-2", 0o644, b"x"),
            Entry::symlink("data/old-link", "old-1"),
            Entry::file("beside", 0o644, b"x"),
        ],
    );
    apply(&root, &[whiteout("data/.wh..wh..opq")]);
    assert_eq!(names(&root.join("data")), [] as [&str; 0]);
    assert_eq!(
        mode(&root.join("data")),
        0o750,
        "the directory itself stays as it was"
    );
    assert_eq!(names(&root), ["beside", "data"]);
}

#[test]
fn an_opaque_whiteout_keeps_what_its_own_layer_adds() {
    let lower = [
        Entry::file("data/old", 0o644, b"old"),
        Entry::file("data/same-name", 0o644, b"old"),
    ];
    let opaque = whiteout("data/.wh..wh..opq");
    let new = Entry::file("data/new", 0o644, b"new");
    let same = Entry::file("data/same-name", 0o644, b"new");
    let dir = Entry::dir("data", 0o755);
    for (name, upper) in [
        (
            "m4-opaque-first",
            vec![dir.clone(), opaque.clone(), new.clone(), same.clone()],
        ),
        (
            "m4-opaque-last",
            vec![dir.clone(), new.clone(), same.clone(), opaque.clone()],
        ),
        (
            "m4-opaque-middle",
            vec![new.clone(), opaque.clone(), same.clone()],
        ),
    ] {
        let (_scratch, root) = fresh(name);
        apply(&root, &lower);
        apply(&root, &upper);
        assert_eq!(names(&root.join("data")), ["new", "same-name"], "{name}");
        assert_eq!(text(&root.join("data/same-name")), "new", "{name}");
    }
}

#[test]
fn an_opaque_whiteout_at_the_top_empties_the_root() {
    let (_scratch, root) = fresh("m4-opaque-root");
    apply(
        &root,
        &[
            Entry::file("a", 0o644, b"x"),
            Entry::file("b/c", 0o644, b"x"),
        ],
    );
    apply(
        &root,
        &[whiteout(".wh..wh..opq"), Entry::file("only", 0o644, b"x")],
    );
    assert_eq!(names(&root), ["only"]);
}

#[test]
fn a_whiteout_hides_from_the_layers_above_too() {
    let (_scratch, root) = fresh("m4-three");
    apply(&root, &[Entry::file("f", 0o644, b"one")]);
    apply(&root, &[whiteout(".wh.f")]);
    assert_eq!(names(&root), [] as [&str; 0]);
    apply(&root, &[Entry::file("f", 0o644, b"three")]);
    assert_eq!(text(&root.join("f")), "three");
}

// What an archive must not be able to do.

/// A directory outside the root, with a file in it that must survive.
fn outside(scratch: &Scratch) -> std::path::PathBuf {
    let outside = scratch.join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("precious"), "untouched").unwrap();
    outside
}

fn assert_untouched(outside: &Path) {
    assert_eq!(
        names(outside),
        ["precious"],
        "nothing was added outside the root"
    );
    assert_eq!(text(&outside.join("precious")), "untouched");
}

#[test]
fn a_path_out_of_the_root_is_refused() {
    for at in 0..4 {
        let (scratch, root) = fresh(&format!("m4-escape-{at}"));
        let outside = outside(&scratch);
        let absolute = outside.join("evil").display().to_string();
        let path = [
            "../outside/evil",
            "a/../../outside/evil",
            absolute.as_str(),
            "..",
        ][at];
        let result = apply_layer(&root, &[Entry::file(path, 0o644, b"evil")]);
        assert!(
            matches!(&result, Err(LayerError::UnsafePath(p)) if p == path),
            "{path:?} should be refused as unsafe, but: {result:?}"
        );
        assert_untouched(&outside);
        assert!(scratch.path().is_dir() && root.is_dir());
    }
}

#[test]
fn a_whiteout_out_of_the_root_is_refused() {
    let (scratch, root) = fresh("m4-escape-whiteout");
    let outside = outside(&scratch);
    for path in [
        "../outside/.wh.precious",
        "../outside/.wh..wh..opq",
        "../.wh.outside",
    ] {
        let result = apply_layer(&root, &[whiteout(path)]);
        assert!(
            matches!(&result, Err(LayerError::UnsafePath(p)) if p == path),
            "{path:?} should be refused as unsafe, but: {result:?}"
        );
    }
    assert_untouched(&outside);
}

#[test]
fn a_member_is_not_written_through_a_link_in_its_path() {
    let (scratch, root) = fresh("m4-through-link");
    let outside = outside(&scratch);
    // The classic attack: first a link that leads out, then a member
    // "inside" it. Once in one layer, once across two.
    let link = Entry::symlink("escape", outside.to_str().unwrap());
    let through = Entry::file("escape/evil", 0o644, b"evil");

    let result = apply_layer(&root, &[link.clone(), through.clone()]);
    assert!(
        matches!(&result, Err(LayerError::UnsafePath(p)) if p == "escape/evil"),
        "writing through a link should be refused, but: {result:?}"
    );
    assert_untouched(&outside);

    let result = apply_layer(&root, std::slice::from_ref(&through));
    assert!(
        matches!(result, Err(LayerError::UnsafePath(_))),
        "the link is there from before"
    );
    assert_untouched(&outside);

    // A relative link that stays inside the root is refused all the
    // same: the rule is about links, not about where they lead.
    apply(
        &root,
        &[Entry::dir("real", 0o755), Entry::symlink("alias", "real")],
    );
    let result = apply_layer(&root, &[Entry::file("alias/file", 0o644, b"x")]);
    assert!(matches!(result, Err(LayerError::UnsafePath(_))));
    assert_eq!(names(&root.join("real")), [] as [&str; 0]);

    // Deeper down as well.
    let result = apply_layer(&root, &[Entry::dir("escape/a/b", 0o755)]);
    assert!(matches!(result, Err(LayerError::UnsafePath(_))));
    assert_untouched(&outside);
}

#[test]
fn a_whiteout_does_not_reach_through_a_link() {
    let (scratch, root) = fresh("m4-whiteout-link");
    let outside = outside(&scratch);
    symlink(&outside, root.join("escape")).unwrap();

    for path in ["escape/.wh.precious", "escape/.wh..wh..opq"] {
        let result = apply_layer(&root, &[whiteout(path)]);
        assert!(
            matches!(&result, Err(LayerError::UnsafePath(p)) if p == path),
            "{path:?} should be refused, but: {result:?}"
        );
        assert_untouched(&outside);
    }

    // A whiteout *of* the link removes the link, and only the link.
    apply(&root, &[whiteout(".wh.escape")]);
    assert!(!exists(&root.join("escape")));
    assert_untouched(&outside);
}

#[test]
fn a_link_at_the_members_own_path_is_replaced_not_followed() {
    let (scratch, root) = fresh("m4-final-link");
    let outside = outside(&scratch);
    symlink(outside.join("precious"), root.join("file")).unwrap();
    symlink(outside.join("not-yet"), root.join("dangling")).unwrap();
    symlink(&outside, root.join("dir")).unwrap();

    apply(
        &root,
        &[
            Entry::file("file", 0o644, b"mine"),
            Entry::file("dangling", 0o644, b"mine"),
            Entry::dir("dir", 0o755),
            Entry::file("dir/inside", 0o644, b"mine"),
        ],
    );
    assert_untouched(&outside);
    for path in ["file", "dangling"] {
        let meta = fs::symlink_metadata(root.join(path)).unwrap();
        assert!(meta.is_file(), "{path} is a file of its own now");
        assert_eq!(text(&root.join(path)), "mine");
    }
    assert!(fs::symlink_metadata(root.join("dir")).unwrap().is_dir());
    assert_eq!(text(&root.join("dir/inside")), "mine");
}

#[test]
fn a_hard_link_stays_inside_the_root() {
    let (scratch, root) = fresh("m4-hardlink");
    let outside = outside(&scratch);
    let precious = outside.join("precious");
    for target in [
        "../outside/precious",
        precious.to_str().unwrap(),
        "",
        ".",
        "a/../../outside/precious",
    ] {
        let result = apply_layer(&root, &[Entry::hardlink("stolen", target)]);
        assert!(
            matches!(&result, Err(LayerError::UnsafePath(p)) if p == "stolen"),
            "a hard link to {target:?} should be refused, but: {result:?}"
        );
        assert!(!exists(&root.join("stolen")));
    }
    // Nor through a link.
    symlink(&outside, root.join("escape")).unwrap();
    let result = apply_layer(&root, &[Entry::hardlink("stolen", "escape/precious")]);
    assert!(matches!(result, Err(LayerError::UnsafePath(_))));
    assert_eq!(
        fs::metadata(&precious).unwrap().nlink(),
        1,
        "no second name was made"
    );
    assert_untouched(&outside);

    // A hard link to something that is not there is the file system's
    // error, not a safety matter.
    let result = apply_layer(&root, &[Entry::hardlink("twin", "missing")]);
    assert!(matches!(result, Err(LayerError::Io(_))), "{result:?}");
}

#[test]
fn a_kind_that_cannot_be_created_is_refused() {
    let (_scratch, root) = fresh("m4-unsupported");
    for flag in *b"346xgL" {
        let odd = Entry {
            kind: Kind::Other(flag),
            ..Entry::file("dev/odd", 0o600, b"")
        };
        let result = apply_layer(&root, &[odd]);
        assert!(
            matches!(&result, Err(LayerError::Unsupported(p)) if p == "dev/odd"),
            "typeflag {} should be unsupported, but: {result:?}",
            flag as char
        );
    }
    assert!(!exists(&root.join("dev/odd")));
}

#[test]
fn every_error_can_be_shown() {
    let errors = [
        LayerError::Tar(TarError::BadChecksum),
        LayerError::UnsafePath("../x".to_owned()),
        LayerError::Unsupported("dev/null".to_owned()),
        LayerError::Io(std::io::Error::other("the disk said no")),
    ];
    for (error, needed) in
        errors
            .iter()
            .zip(["BadChecksum", "../x", "dev/null", "the disk said no"])
    {
        let shown = error.to_string();
        assert!(
            shown.contains(needed),
            "{error:?} should mention {needed:?}: {shown:?}"
        );
    }
}

// Whole images.

fn archive(entries: &[Entry]) -> Vec<u8> {
    write_archive(entries).expect("the layer is written")
}

/// Three layers as an image has them.
fn image() -> Vec<Vec<u8>> {
    vec![
        archive(&[
            Entry::dir("./", 0o755),
            Entry::dir("./bin/", 0o755),
            Entry::file("./bin/tool", 0o755, b"v1"),
            Entry::dir("./etc/", 0o755),
            Entry::file("./etc/config", 0o644, b"debug=1\n"),
            Entry::dir("./var/cache/", 0o755),
            Entry::file("./var/cache/blob", 0o644, &[5u8; 3000]),
            Entry::dir("./tmp/", 0o1777),
        ]),
        archive(&[
            Entry::file("bin/tool", 0o755, b"v2"),
            Entry::symlink("bin/t", "tool"),
            whiteout("etc/.wh.config"),
            Entry::dir("var/cache", 0o700),
            whiteout("var/cache/.wh..wh..opq"),
            Entry::file("var/cache/index", 0o600, b"fresh"),
        ]),
        archive(&[
            Entry::file("etc/config", 0o600, b"debug=0\n"),
            whiteout("bin/.wh.t"),
        ]),
    ]
}

fn assert_is_the_image(root: &Path) {
    assert_eq!(names(root), ["bin", "etc", "tmp", "var"]);
    assert_eq!(names(&root.join("bin")), ["tool"]);
    assert_eq!(text(&root.join("bin/tool")), "v2");
    assert_eq!(text(&root.join("etc/config")), "debug=0\n");
    assert_eq!(mode(&root.join("etc/config")), 0o600);
    assert_eq!(names(&root.join("var/cache")), ["index"]);
    assert_eq!(mode(&root.join("var/cache")), 0o700);
    assert_eq!(mode(&root.join("tmp")), 0o1777);
}

#[test]
fn an_image_is_its_layers_in_order() {
    let scratch = Scratch::new("m4-image");
    let root = scratch.join("made/on/the/way/root");
    unpack(&root, &image()).expect("the image is unpacked");
    assert_is_the_image(&root);
}

#[test]
fn the_order_of_the_layers_matters() {
    let scratch = Scratch::new("m4-image-order");
    let root = scratch.join("root");
    let mut layers = image();
    layers.swap(1, 2);
    unpack(&root, &layers).expect("the image is unpacked");
    assert!(
        !exists(&root.join("etc/config")),
        "the whiteout now comes after the file it removes"
    );
    assert_eq!(
        fs::read_link(root.join("bin/t")).unwrap(),
        Path::new("tool")
    );
}

#[test]
fn a_broken_layer_stops_the_unpacking() {
    let scratch = Scratch::new("m4-image-broken");
    let root = scratch.join("root");
    let mut layers = image();
    layers[1][0] ^= 1;
    let result = unpack(&root, &layers);
    assert!(
        matches!(result, Err(LayerError::Tar(TarError::BadChecksum))),
        "{result:?}"
    );
    assert_eq!(
        text(&root.join("bin/tool")),
        "v1",
        "the layers before it were applied"
    );
}

#[test]
fn box_unpack_unpacks_an_image() {
    let scratch = Scratch::new("m4-box-unpack");
    let mut args = vec![
        "unpack".to_owned(),
        scratch.join("root").display().to_string(),
    ];
    for (at, layer) in image().iter().enumerate() {
        let file = scratch.join(&format!("layer-{at}.tar"));
        fs::write(&file, layer).unwrap();
        args.push(file.display().to_string());
    }
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let output = run_box(&args);
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    assert_is_the_image(&scratch.join("root"));
}

#[test]
fn box_unpack_reports_what_went_wrong() {
    let scratch = Scratch::new("m4-box-unpack-bad");
    let root = scratch.join("root");
    let missing = scratch.join("missing.tar");
    let output = run_box(&["unpack", root.to_str().unwrap(), missing.to_str().unwrap()]);
    assert_eq!(code(&output), 125, "a layer that is not there");
    assert!(
        err(&output).starts_with("box: "),
        "stderr: {}",
        err(&output)
    );
    assert!(
        err(&output).contains("missing.tar"),
        "stderr: {}",
        err(&output)
    );

    let evil = scratch.join("evil.tar");
    fs::write(&evil, archive(&[Entry::file("../evil", 0o644, b"x")])).unwrap();
    let output = run_box(&["unpack", root.to_str().unwrap(), evil.to_str().unwrap()]);
    assert_eq!(code(&output), 125, "a layer that reaches out of the root");
    assert!(err(&output).contains("../evil"), "stderr: {}", err(&output));
    assert!(!exists(&scratch.join("evil")));
}
