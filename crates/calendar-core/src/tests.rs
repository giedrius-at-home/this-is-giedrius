use calendar_types::{Origin, Read, Role};

use super::*;

fn service() -> (Service, std::path::PathBuf) {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "calendar-core-test-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    (Service::open(&dir.join("calendar.sqlite3")).unwrap(), dir)
}

fn all_day(google_id: &str, title: &str, first: &str, last: &str) -> Read {
    Read {
        google_id: google_id.into(),
        title: title.into(),
        location: String::new(),
        all_day: true,
        first_day: first.into(),
        last_day: last.into(),
        starts_at: None,
        ends_at: None,
        repeating: false,
    }
}

fn timed(google_id: &str, title: &str, day: &str) -> Read {
    Read {
        starts_at: Some(format!("{day}T19:00:00+01:00")),
        ends_at: Some(format!("{day}T21:00:00+01:00")),
        all_day: false,
        location: "Home".into(),
        ..all_day(google_id, title, day, day)
    }
}

fn titles(entries: &[calendar_types::Entry]) -> Vec<&str> {
    entries.iter().map(|e| e.title.as_str()).collect()
}

fn with_calendar(s: &Service) {
    s.set_calendars(&[("work".into(), "Work".into(), false, true)])
        .unwrap();
}

const WINDOW: (&str, &str) = ("2026-12-01", "2027-01-31");

#[test]
fn default_roles() {
    assert_eq!(default_role(true, true), Role::Details);
    assert_eq!(default_role(false, true), Role::Events);
    assert_eq!(default_role(false, false), Role::NotRead);
}

#[test]
fn a_window_is_stored_and_read_back() {
    let (s, _dir) = service();
    with_calendar(&s);
    let read = [
        all_day("a", "In Lithuania", "2026-12-22", "2027-01-10"),
        timed("b", "Dinner", "2026-12-13"),
    ];
    s.store_window("work", WINDOW.0, WINDOW.1, &read).unwrap();
    let found = s.entries_between("2026-12-01", "2026-12-31").unwrap();
    assert_eq!(titles(&found), ["Dinner", "In Lithuania"]);
    assert_eq!(found[0].origin, Origin::Google);
    assert_eq!(found[0].location, "Home");
    assert_eq!(
        titles(&s.entries_on("2027-01-10").unwrap()),
        ["In Lithuania"]
    );
    assert!(s.entries_on("2027-01-11").unwrap().is_empty());
}

#[test]
fn the_same_google_id_keeps_its_id_and_takes_the_new_title_and_days() {
    let (s, _dir) = service();
    with_calendar(&s);
    s.store_window(
        "work",
        WINDOW.0,
        WINDOW.1,
        &[timed("a", "Dinner", "2026-12-13")],
    )
    .unwrap();
    let before = s.entries_between(WINDOW.0, WINDOW.1).unwrap();
    s.store_window(
        "work",
        WINDOW.0,
        WINDOW.1,
        &[timed("a", "Late dinner", "2026-12-14")],
    )
    .unwrap();
    let after = s.entries_between(WINDOW.0, WINDOW.1).unwrap();
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].id, before[0].id);
    assert_eq!(after[0].title, "Late dinner");
    assert_eq!(after[0].first_day, "2026-12-14");
}

#[test]
fn an_entry_missing_from_the_next_read_is_removed() {
    let (s, _dir) = service();
    with_calendar(&s);
    let read = [
        timed("a", "Dinner", "2026-12-13"),
        timed("b", "Lunch", "2026-12-14"),
    ];
    s.store_window("work", WINDOW.0, WINDOW.1, &read).unwrap();
    s.store_window("work", WINDOW.0, WINDOW.1, &read[1..])
        .unwrap();
    assert_eq!(
        titles(&s.entries_between(WINDOW.0, WINDOW.1).unwrap()),
        ["Lunch"]
    );
    let all = s.entries_with_removed(WINDOW.0, WINDOW.1).unwrap();
    assert_eq!(titles(&all), ["Dinner", "Lunch"]);
    assert!(all[0].removed && !all[1].removed);
}

#[test]
fn an_entry_outside_the_window_is_left_alone() {
    let (s, _dir) = service();
    with_calendar(&s);
    s.store_window(
        "work",
        "2026-11-01",
        "2026-11-30",
        &[timed("a", "Old", "2026-11-05")],
    )
    .unwrap();
    s.store_window("work", "2026-12-01", "2026-12-31", &[])
        .unwrap();
    assert_eq!(
        titles(&s.entries_between("2026-11-01", "2026-11-30").unwrap()),
        ["Old"]
    );
}

#[test]
fn a_removed_entry_that_returns_keeps_its_id_and_plain() {
    let (s, _dir) = service();
    with_calendar(&s);
    let read = [timed("a", "Dinner", "2026-12-13")];
    s.store_window("work", WINDOW.0, WINDOW.1, &read).unwrap();
    let id = s.entries_between(WINDOW.0, WINDOW.1).unwrap()[0].id.clone();
    s.store_window("work", WINDOW.0, WINDOW.1, &[]).unwrap();
    assert!(s.entries_between(WINDOW.0, WINDOW.1).unwrap().is_empty());
    s.conn()
        .execute("UPDATE entries SET plain = 1 WHERE google_id = 'a'", [])
        .unwrap();
    s.store_window("work", WINDOW.0, WINDOW.1, &read).unwrap();
    let back = s.entries_between(WINDOW.0, WINDOW.1).unwrap();
    assert_eq!(back.len(), 1);
    assert_eq!(back[0].id, id);
    assert!(back[0].plain && !back[0].removed);
}

#[test]
fn not_read_removes_and_reading_again_restores_the_ids() {
    let (s, _dir) = service();
    with_calendar(&s);
    let read = [timed("a", "Dinner", "2026-12-13")];
    s.store_window("work", WINDOW.0, WINDOW.1, &read).unwrap();
    let before = s.entries_between(WINDOW.0, WINDOW.1).unwrap();
    s.set_role("work", Role::NotRead).unwrap();
    assert!(s.entries_between(WINDOW.0, WINDOW.1).unwrap().is_empty());
    s.set_role("work", Role::Events).unwrap();
    s.store_window("work", WINDOW.0, WINDOW.1, &read).unwrap();
    assert_eq!(s.entries_between(WINDOW.0, WINDOW.1).unwrap(), before);
}

#[test]
fn a_window_of_a_not_read_calendar_stores_nothing() {
    let (s, _dir) = service();
    with_calendar(&s);
    let read = [timed("a", "Dinner", "2026-12-13")];
    s.store_window("work", WINDOW.0, WINDOW.1, &read).unwrap();
    // A sync that fetched before the owner chose "Not read" stores after.
    s.set_role("work", Role::NotRead).unwrap();
    s.store_window("work", WINDOW.0, WINDOW.1, &read).unwrap();
    assert!(s.entries_between(WINDOW.0, WINDOW.1).unwrap().is_empty());
    let all = s.entries_with_removed(WINDOW.0, WINDOW.1).unwrap();
    assert_eq!(all.len(), 1);
    assert!(all[0].removed);
}

#[test]
fn a_window_of_an_unknown_calendar_stores_nothing() {
    let (s, _dir) = service();
    with_calendar(&s);
    s.store_window(
        "gone",
        WINDOW.0,
        WINDOW.1,
        &[timed("a", "Dinner", "2026-12-13")],
    )
    .unwrap();
    assert!(
        s.entries_with_removed(WINDOW.0, WINDOW.1)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_vanished_calendar_takes_its_entries() {
    let (s, _dir) = service();
    s.set_calendars(&[
        ("work".into(), "Work".into(), false, true),
        ("home".into(), "Home".into(), true, true),
    ])
    .unwrap();
    s.store_window(
        "work",
        WINDOW.0,
        WINDOW.1,
        &[timed("a", "Dinner", "2026-12-13")],
    )
    .unwrap();
    s.set_calendars(&[("home".into(), "Home".into(), true, true)])
        .unwrap();
    assert!(s.entries_between(WINDOW.0, WINDOW.1).unwrap().is_empty());
    let ids: Vec<String> = s.calendars().unwrap().into_iter().map(|c| c.id).collect();
    assert_eq!(ids, ["home"]);
}

#[test]
fn a_known_calendar_keeps_its_role() {
    let (s, _dir) = service();
    with_calendar(&s);
    assert_eq!(s.calendars().unwrap()[0].role, Role::Events);
    s.set_role("work", Role::Details).unwrap();
    s.set_calendars(&[("work".into(), "Work renamed".into(), false, true)])
        .unwrap();
    let calendars = s.calendars().unwrap();
    assert_eq!(calendars[0].role, Role::Details);
    assert_eq!(calendars[0].name, "Work renamed");
}

#[test]
fn removing_google_entries_leaves_the_apps_own() {
    let (s, _dir) = service();
    with_calendar(&s);
    s.store_window(
        "work",
        WINDOW.0,
        WINDOW.1,
        &[timed("a", "Dinner", "2026-12-13")],
    )
    .unwrap();
    s.conn()
        .execute(
            "INSERT INTO entries (calendar_id, title, all_day, first_day, last_day, origin)
             VALUES ('', 'Mine', 1, '2026-12-13', '2026-12-13', 'app')",
            [],
        )
        .unwrap();
    s.remove_google_entries().unwrap();
    let left = s.entries_between(WINDOW.0, WINDOW.1).unwrap();
    assert_eq!(titles(&left), ["Mine"]);
    assert_eq!(left[0].origin, Origin::App);
}

#[test]
fn a_disconnect_removes_googles_entries_and_the_last_sync_at_once() {
    let (s, _dir) = service();
    s.set_calendars(&[("activities".into(), "Activities".into(), false, true)])
        .unwrap();
    s.store_window(
        "activities",
        WINDOW.0,
        WINDOW.1,
        &[timed("a", "Dinner", "2026-12-13")],
    )
    .unwrap();
    s.set_setting("last_sync", "2026-12-15T08:00:00Z").unwrap();
    // The last sync cannot be cleared: nothing is marked removed either.
    s.conn()
        .execute_batch(
            "CREATE TRIGGER stuck BEFORE UPDATE ON settings
             BEGIN SELECT RAISE(ABORT, 'stuck'); END;",
        )
        .unwrap();
    assert!(s.forget_google().is_err());
    let kept = s.entries_between(WINDOW.0, WINDOW.1).unwrap();
    assert_eq!(titles(&kept), ["Dinner"]);
    s.conn().execute_batch("DROP TRIGGER stuck").unwrap();
    s.forget_google().unwrap();
    assert!(s.entries_between(WINDOW.0, WINDOW.1).unwrap().is_empty());
    assert_eq!(s.setting("last_sync").unwrap().as_deref(), Some(""));
}

#[test]
fn settings_are_kept() {
    let (s, _dir) = service();
    assert_eq!(s.setting("k").unwrap(), None);
    s.set_setting("k", "1").unwrap();
    s.set_setting("k", "2").unwrap();
    assert_eq!(s.setting("k").unwrap().as_deref(), Some("2"));
}

#[test]
fn an_app_entry_is_all_day_with_no_calendar() {
    let (s, _dir) = service();
    let made = s
        .create_app_entry("Parents in NL", "2026-11-30", "2026-12-05", false)
        .unwrap();
    let found = s.entries_on("2026-12-01").unwrap();
    assert_eq!(found, [made]);
    let e = &found[0];
    assert_eq!(e.origin, Origin::App);
    assert_eq!(e.calendar_id, "");
    assert_eq!(e.google_id, None);
    assert!(e.all_day && !e.repeating && !e.removed && !e.plain);
    assert_eq!((e.starts_at.clone(), e.ends_at.clone()), (None, None));
}

#[test]
fn an_app_entry_outlives_a_sync_and_a_disconnect() {
    let (s, _dir) = service();
    s.set_calendars(&[("activities".into(), "Activities".into(), false, true)])
        .unwrap();
    s.create_app_entry("Trip", "2026-12-01", "2026-12-02", true)
        .unwrap();
    s.store_window("activities", "2026-11-01", "2027-12-31", &[])
        .unwrap();
    s.remove_google_entries().unwrap();
    assert_eq!(
        titles(&s.entries_between("2026-12-01", "2026-12-01").unwrap()),
        ["Trip"]
    );
}

#[test]
fn an_app_entry_is_updated_and_removed() {
    let (s, _dir) = service();
    let made = s
        .create_app_entry("Trip", "2026-12-01", "2026-12-02", false)
        .unwrap();
    s.update_app_entry(&made.id, "Longer trip", "2026-12-01", "2026-12-09")
        .unwrap();
    let found = s.entries_on("2026-12-09").unwrap();
    assert_eq!(titles(&found), ["Longer trip"]);
    s.remove_app_entry(&made.id).unwrap();
    assert!(
        s.entries_between("2026-12-01", "2026-12-31")
            .unwrap()
            .is_empty()
    );
    let all = s.all_entries().unwrap();
    assert_eq!(all.len(), 1);
    assert!(all[0].removed);
    s.update_app_entry(&made.id, "Back", "2026-12-03", "2026-12-04")
        .unwrap();
    let all = s.all_entries().unwrap();
    assert!(!all[0].removed);
    assert_eq!(all[0].first_day, "2026-12-03");
}

#[test]
fn a_google_entry_takes_plain_but_no_app_change() {
    let (s, _dir) = service();
    with_calendar(&s);
    let read = [all_day("g", "Udipta's Defence", "2026-12-10", "2026-12-10")];
    s.store_window("work", WINDOW.0, WINDOW.1, &read).unwrap();
    let id = s.all_entries().unwrap()[0].id.clone();
    let wording = "An entry from Google is changed in Google Calendar.";
    assert_eq!(
        s.update_app_entry(&id, "x", "2026-12-10", "2026-12-10"),
        Err(wording.to_owned())
    );
    assert_eq!(s.remove_app_entry(&id), Err(wording.to_owned()));
    s.set_plain(&id, true).unwrap();
    s.store_window("work", WINDOW.0, WINDOW.1, &read).unwrap();
    let e = &s.all_entries().unwrap()[0];
    assert!(e.plain && !e.removed);
}

#[test]
fn an_unknown_entry_is_an_error() {
    let (s, _dir) = service();
    let wording = Err("That calendar entry is not known.".to_owned());
    assert_eq!(s.set_plain("999", true), wording);
    assert_eq!(s.remove_app_entry("999"), wording);
    assert_eq!(
        s.update_app_entry("999", "x", "2026-12-01", "2026-12-01"),
        wording
    );
    assert!(s.set_plain("abc", true).is_err());
}

#[test]
fn all_entries_come_by_first_day_then_start_then_id() {
    let (s, _dir) = service();
    with_calendar(&s);
    s.store_window(
        "work",
        WINDOW.0,
        WINDOW.1,
        &[timed("t", "Dinner", "2026-12-05")],
    )
    .unwrap();
    s.create_app_entry("B", "2026-12-05", "2026-12-05", false)
        .unwrap();
    s.create_app_entry("A", "2026-12-01", "2026-12-01", false)
        .unwrap();
    assert_eq!(titles(&s.all_entries().unwrap()), ["A", "B", "Dinner"]);
}

#[test]
fn a_calendar_is_unread_until_a_window_of_it_is_stored() {
    let (s, _dir) = service();
    // Added: unread until its first window.
    with_calendar(&s);
    assert_eq!(s.unread_calendars().unwrap(), ["work"]);
    s.store_window("work", WINDOW.0, WINDOW.1, &[]).unwrap();
    assert!(s.unread_calendars().unwrap().is_empty());

    // Events → Details is still read: no marker.
    s.set_role("work", Role::Details).unwrap();
    assert!(s.unread_calendars().unwrap().is_empty());
    s.set_role("work", Role::Events).unwrap();
    assert!(s.unread_calendars().unwrap().is_empty());

    // Not read → Events: unread again until the next window.
    s.set_role("work", Role::NotRead).unwrap();
    s.set_role("work", Role::Events).unwrap();
    assert_eq!(s.unread_calendars().unwrap(), ["work"]);
    s.store_window("work", WINDOW.0, WINDOW.1, &[]).unwrap();
    assert!(s.unread_calendars().unwrap().is_empty());

    // A known calendar seen again stays read; one that vanished and came
    // back is unread.
    with_calendar(&s);
    assert!(s.unread_calendars().unwrap().is_empty());
    s.set_calendars(&[]).unwrap();
    with_calendar(&s);
    assert_eq!(s.unread_calendars().unwrap(), ["work"]);
}

#[test]
fn the_general_note_is_kept_until_it_is_changed() {
    let (s, _dir) = service();
    assert!(s.general_note().unwrap().is_empty());
    let saved = s
        .save_general_note(" Swim ", "Lift\nheavy", "2026-12-14")
        .unwrap();
    assert_eq!(
        (saved.can.as_str(), saved.cannot.as_str()),
        ("Swim", "Lift\nheavy")
    );
    assert_eq!(s.general_note().unwrap(), saved);
    // Forgetting Google leaves the owner's own words alone.
    s.forget_google().unwrap();
    assert_eq!(s.general_note().unwrap(), saved);

    let long = "a".repeat(calendar_types::GeneralNote::MAX + 1);
    assert!(s.save_general_note(&long, "", "2026-12-15").is_err());
    assert_eq!(s.general_note().unwrap(), saved);
    assert!(
        s.save_general_note("", "", "2026-12-15")
            .unwrap()
            .is_empty()
    );
}
