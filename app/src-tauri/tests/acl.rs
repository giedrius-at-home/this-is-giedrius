//! Tauri denies any app command without an ACL permission, so every command
//! the app registers must be in build.rs `COMMANDS` and allowed by the
//! default capability. Read as text: build.rs and main.rs are not importable.

const MAIN: &str = include_str!("../src/main.rs");
const BUILD: &str = include_str!("../build.rs");
const CAPABILITY: &str = include_str!("../capabilities/default.json");

fn between<'a>(text: &'a str, start: &str, end: &str) -> &'a str {
    let from = text.find(start).expect("start marker") + start.len();
    let len = text[from..].find(end).expect("end marker");
    &text[from..from + len]
}

#[test]
fn every_registered_command_is_listed_and_allowed() {
    let registered: Vec<&str> = between(MAIN, "generate_handler![", "]")
        .split(',')
        .map(|c| c.trim().rsplit("::").next().unwrap_or_default())
        .filter(|c| !c.is_empty())
        .collect();
    assert!(registered.len() > 50, "parsed {registered:?}");
    let listed: Vec<&str> = between(BUILD, "const COMMANDS: &[&str] = &[", "];")
        .split(',')
        .map(|c| c.trim().trim_matches('"'))
        .filter(|c| !c.is_empty())
        .collect();
    for command in registered {
        assert!(
            listed.contains(&command),
            "{command} missing from build.rs COMMANDS"
        );
        let allow = format!("\"allow-{}\"", command.replace('_', "-"));
        assert!(
            CAPABILITY.contains(&allow),
            "{allow} missing from capabilities/default.json"
        );
    }
}

const LEARN_NAMES: &str = include_str!("../../../crates/learn-commands/src/names.rs");
const LEARN_CAPABILITY: &str = include_str!("../capabilities/learn.json");

/// Learn's commands are answered by name (`learn.rs`), not registered:
/// each of the one list must be allowed by the capability build.rs writes.
#[test]
fn every_learn_command_is_allowed() {
    let names: Vec<&str> = LEARN_NAMES
        .split('"')
        .filter(|piece| piece.starts_with("learn_"))
        .collect();
    assert!(names.len() > 20, "parsed {names:?}");
    assert!(BUILD.contains("include!(\"../../crates/learn-commands/src/names.rs\")"));
    for name in names {
        let allow = format!("\"allow-{}\"", name.replace('_', "-"));
        assert!(
            LEARN_CAPABILITY.contains(&allow),
            "{allow} missing from capabilities/learn.json"
        );
    }
}

const MOVE_NAMES: &str = include_str!("../../../crates/move-commands/src/names.rs");
const MOVE_CAPABILITY: &str = include_str!("../capabilities/move.json");

/// Move's commands are answered by name (`moves.rs`), not registered:
/// each of the one list must be allowed by the capability build.rs writes.
#[test]
fn every_move_command_is_allowed() {
    let names: Vec<&str> = MOVE_NAMES
        .split('"')
        .filter(|piece| piece.starts_with("move_"))
        .collect();
    assert!(names.len() > 30, "parsed {names:?}");
    assert!(BUILD.contains("include!(\"../../crates/move-commands/src/names.rs\")"));
    for name in names {
        let allow = format!("\"allow-{}\"", name.replace('_', "-"));
        assert!(
            MOVE_CAPABILITY.contains(&allow),
            "{allow} missing from capabilities/move.json"
        );
    }
}
