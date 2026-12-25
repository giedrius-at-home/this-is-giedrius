use move_types::{
    Exercise, ExerciseDraft, Food, Load, MeasurementsDraft, Picture, QuickSession, Scan,
    SessionAnswers, Set, Settings,
};

use super::*;

fn service() -> (Service, std::path::PathBuf) {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "move-core-test-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    (Service::open(&dir.join("move.sqlite3")).unwrap(), dir)
}

fn pull_ups(date: &str) -> ExerciseDraft {
    ExerciseDraft {
        date: date.into(),
        exercise: Exercise {
            name: "Pull ups".into(),
            load: Load::Assist,
            sets: vec![Set::of(8, 40.0); 3],
            ..Exercise::default()
        },
        ..ExerciseDraft::default()
    }
}

fn at(text: &str) -> jiff::Timestamp {
    text.parse().unwrap()
}

#[test]
fn an_exercise_makes_the_days_workout_and_is_remembered() {
    let (s, dir) = service();
    let workout = s.save_exercise(pull_ups("2026-12-01")).unwrap();
    assert_eq!(workout.exercises.len(), 1);
    let again = s.save_exercise(pull_ups("2026-12-01")).unwrap();
    assert_eq!(again.id, workout.id);
    assert_eq!(again.exercises.len(), 2);

    let known = s.known_exercises().unwrap();
    assert_eq!(known.len(), 1);
    assert_eq!(known[0].times, 2);
    assert_eq!(known[0].last_sets.len(), 3);

    // Less help is the better day.
    let mut lighter = pull_ups("2026-12-03");
    lighter.exercise.sets = vec![Set::of(8, 35.0), Set::of(6, 30.0)];
    s.save_exercise(lighter).unwrap();
    let history = s.exercise_history("pull ups").unwrap();
    assert_eq!(history.last().unwrap().best_kg, 30.0);
    assert_eq!(history.last().unwrap().reps, 14);

    // Deleting the only exercises removes the workout too.
    for e in &again.exercises {
        s.delete_exercise(&e.id).unwrap();
    }
    assert_eq!(s.workouts(10).unwrap().len(), 1);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn an_exercise_by_time_is_saved_with_its_seconds() {
    let (s, dir) = service();
    let plank = |sets: Vec<Set>| {
        let mut draft = pull_ups("2026-12-01");
        draft.exercise = Exercise {
            name: "Plank".into(),
            load: Load::Time,
            sets,
            ..Exercise::default()
        };
        draft
    };
    assert!(s.save_exercise(plank(vec![Set::of(8, 0.0)])).is_err());
    assert!(
        s.save_exercise(plank(vec![Set::timed(MAX_SECS + 1)]))
            .is_err()
    );
    let sets = vec![Set::timed(45), Set::timed(60)];
    let saved = s.save_exercise(plank(sets.clone())).unwrap();
    assert_eq!(saved.exercises[0].load, Load::Time);
    assert_eq!(saved.exercises[0].sets, sets);
    let known = s.known_exercises().unwrap();
    assert_eq!((known[0].load, &known[0].last_sets), (Load::Time, &sets));
    assert_eq!(s.exercise_history("plank").unwrap()[0].best_secs, 60);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn a_set_of_repetitions_is_written_as_before() {
    let text = serde_json::to_string(&Set::of(8, 40.0)).unwrap();
    assert_eq!(text, r#"{"reps":8,"kg":40.0}"#);
    let back: Set = serde_json::from_str(r#"{"secs":45}"#).unwrap();
    assert_eq!(back, Set::timed(45));
}

#[test]
fn the_kind_names_a_workout_that_has_no_name() {
    let (s, dir) = service();
    let of_kind = |kind: &str| ExerciseDraft {
        kind: kind.into(),
        ..pull_ups("2026-12-01")
    };
    assert_eq!(s.save_exercise(of_kind("")).unwrap().title, "");
    let named = s.save_exercise(of_kind(" Pull ")).unwrap();
    assert_eq!(named.title, "Pull");
    // A set more of an exercise already there, on another kind's chip.
    let mut more = of_kind("Legs");
    more.exercise.id = named.exercises[0].id.clone();
    let kept = s.save_exercise(more).unwrap();
    assert_eq!((kept.title.as_str(), kept.exercises.len()), ("Pull", 2));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn a_described_session_becomes_the_days_workout() {
    let (s, dir) = service();
    s.save_exercise(pull_ups("2026-12-01")).unwrap();
    let answers = |did: &str, went: &str| SessionAnswers {
        date: "2026-12-03".into(),
        kind: "Pull".into(),
        did: did.into(),
        went: went.into(),
    };
    // A model that is down, or an answer that cannot be saved whole, saves nothing.
    assert!(
        s.log_session(&answers("pullups 3x8", ""), |_, _| Err("down".into()))
            .is_err()
    );
    let too_many = format!(
        r#"{{"exercises": [{{"name": "Rows", "sets": [{{"reps": 8, "kg": 50}}]}},
            {{"name": "Curls", "sets": [{}]}}]}}"#,
        vec![r#"{"reps": 1, "kg": 5}"#; 31].join(",")
    );
    assert!(
        s.log_session(&answers("rows and curls", ""), |_, _| Ok(too_many))
            .is_err()
    );
    assert_eq!(s.workouts(10).unwrap().len(), 1);

    let workout = s
        .log_session(&answers("pullups 2x8 with 35 help, bike", "Strong"), |model, prompt| {
            assert_eq!(model, "mistral-small-latest");
            assert!(prompt.contains("\"Pull ups\" (assist)"));
            Ok(r#"{"exercises": [{"name": "pull ups", "sets": [{"reps": 8, "kg": 35}, {"reps": 8, "kg": 35}]}],
                   "other": "bike"}"#
                .into())
        })
        .unwrap();
    assert_eq!(workout.title, "Pull");
    assert_eq!(workout.note, "Strong; bike");
    assert_eq!(workout.exercises.len(), 1);
    assert_eq!(workout.exercises[0].name, "Pull ups");
    assert_eq!(workout.exercises[0].load, Load::Assist);

    // More of the same day is added; without a description the model is not asked.
    let more = s
        .log_session(
            &SessionAnswers {
                kind: String::new(),
                ..answers("", "Tired at the end")
            },
            |_, _| unreachable!(),
        )
        .unwrap();
    assert_eq!(more.title, "Pull");
    assert_eq!(more.note, "Strong; bike; Tired at the end");
    assert_eq!(more.exercises.len(), 1);
    assert!(
        s.log_session(
            &SessionAnswers {
                date: "2026-12-03".into(),
                ..SessionAnswers::default()
            },
            |_, _| unreachable!()
        )
        .is_err()
    );
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn a_ticked_session_is_saved_whole_or_not_at_all() {
    let (s, dir) = service();
    let exercise = |name: &str, sets: usize| Exercise {
        // An id from last time's workout must not change that workout.
        id: "1".into(),
        name: name.into(),
        sets: vec![Set::of(8, 40.0); sets],
        ..Exercise::default()
    };
    let session = |exercises: Vec<Exercise>| QuickSession {
        date: "2026-12-03".into(),
        kind: "Pull".into(),
        went: "Strong".into(),
        exercises,
    };
    s.save_exercise(pull_ups("2026-12-01")).unwrap();
    assert!(
        s.save_session(session(vec![exercise("Rows", 3), exercise("Curls", 31)]))
            .is_err()
    );
    assert!(
        s.save_session(QuickSession {
            date: "2026-12-03".into(),
            ..QuickSession::default()
        })
        .is_err()
    );
    assert_eq!(s.workouts(10).unwrap().len(), 1);

    let workout = s
        .save_session(session(vec![exercise("Rows", 3), exercise("Curls", 2)]))
        .unwrap();
    assert_eq!(
        (workout.title.as_str(), workout.note.as_str()),
        ("Pull", "Strong")
    );
    let names: Vec<&str> = workout.exercises.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["Rows", "Curls"]);
    let all = s.workouts(10).unwrap();
    assert_eq!(all[1].exercises[0].name, "Pull ups");
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn bad_exercises_are_refused() {
    let (s, dir) = service();
    let mut draft = pull_ups("2026-12-01");
    draft.exercise.sets.clear();
    assert!(s.save_exercise(draft).is_err());
    let mut draft = pull_ups("yesterday");
    assert!(s.save_exercise(draft.clone()).is_err());
    draft.date = "2026-12-01".into();
    draft.exercise.name = "  ".into();
    assert!(s.save_exercise(draft).is_err());
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn today_counts_the_week_against_the_plan() {
    let (s, dir) = service();
    s.save_settings(Settings {
        sessions_per_week: 2,
        gym_days: vec![1, 3, 5],
        ..Settings::default()
    })
    .unwrap();
    // Two full weeks that met the plan, then one visit this week.
    for date in [
        "2026-11-16",
        "2026-11-18",
        "2026-11-23",
        "2026-11-27",
        "2026-11-30",
    ] {
        s.save_exercise(pull_ups(date)).unwrap();
    }
    // 2026-12-04 is a Friday.
    let today = s.today("2026-12-04").unwrap();
    assert_eq!(today.days_since_gym, Some(4));
    assert_eq!(today.last_gym.as_deref(), Some("2026-11-30"));
    assert_eq!(today.week_sessions, 1);
    assert_eq!(today.week_target, 2);
    assert!(today.planned_today);
    assert_eq!(today.streak_weeks, 2);
    assert_eq!(today.weeks.len(), 12);
    assert_eq!(today.weeks.last().unwrap().start, "2026-11-30");
    assert!(today.workout.is_none());
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn food_is_kept_with_the_drinks() {
    let (s, dir) = service();
    let food = |date: &str, name: &str, drinks: Option<f64>| Food {
        date: date.into(),
        name: name.into(),
        drinks,
        ..Food::default()
    };
    s.save_food(food("2026-11-30", "Beer", Some(1.5))).unwrap();
    let saved = s.save_food(food("2026-12-02", "Skyr", None)).unwrap();
    s.save_food(food("2026-12-02", "Wine", Some(2.0))).unwrap();
    let day = s.food_day("2026-12-02").unwrap();
    assert_eq!(day.entries.len(), 2);
    assert_eq!(day.drinks, 2.0);
    assert_eq!(day.history.len(), 14);
    assert_eq!(day.known.len(), 3);
    assert_eq!(day.unsorted, 3);
    // Monday to Wednesday.
    let today = s.today("2026-12-02").unwrap();
    assert_eq!(today.drinks_week, 3.5);
    assert_eq!((today.food_entries, today.drinks_today), (2, 2.0));

    s.delete_food(&saved.id).unwrap();
    assert_eq!(s.food_day("2026-12-02").unwrap().entries.len(), 1);
    assert!(
        s.save_food(Food {
            date: "2026-12-02".into(),
            ..Food::default()
        })
        .is_err()
    );
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn food_is_sorted_into_kinds_and_shows_as_trends() {
    let (s, dir) = service();
    let food = |date: &str, name: &str| Food {
        date: date.into(),
        name: name.into(),
        ..Food::default()
    };
    let kinds = |list: &[&str]| list.iter().map(|k| (*k).to_owned()).collect::<Vec<_>>();
    s.save_food(food("2026-11-10", "Salmon salad")).unwrap();
    s.save_food(food("2026-11-30", "salmon salad")).unwrap();
    let beer = s.save_food(food("2026-12-02", "A pint of beer")).unwrap();
    assert_eq!(beer.kinds, None);
    assert_eq!(
        s.unsorted_foods(10).unwrap(),
        ["A pint of beer", "salmon salad"]
    );

    let one = |item: food::Item| food::Sorted { items: vec![item] };
    s.sort_food(
        "Salmon salad",
        &one(food::Item {
            kinds: kinds(&["vegetables", "fish", "nonsense"]),
            ..food::Item::default()
        }),
    )
    .unwrap();
    s.sort_food(
        "A pint of beer",
        &one(food::Item {
            kinds: kinds(&["alcohol"]),
            drinks: Some(2.0),
            ..food::Item::default()
        }),
    )
    .unwrap();
    assert!(s.unsorted_foods(10).unwrap().is_empty());

    let day = s.food_day("2026-12-02").unwrap();
    assert_eq!(day.unsorted, 0);
    assert_eq!(day.entries[0].kinds, Some(kinds(&["alcohol"])));
    assert_eq!(day.drinks, 2.0);
    assert_eq!(day.logged_before, 1);
    let trend = |kind: &str| {
        day.trends
            .iter()
            .find(|t| t.kind == kind)
            .map(|t| (t.days, t.before))
    };
    assert_eq!(trend("fish"), Some((1, 1)));
    assert_eq!(trend("alcohol"), Some((1, 0)));
    assert_eq!(trend("fruit"), None);
    let last = day.history.last().unwrap();
    assert!(last.logged && last.kinds == kinds(&["alcohol"]));
    assert_eq!(
        s.today("2026-12-02").unwrap().food_kinds,
        kinds(&["alcohol"])
    );

    // A food eaten before needs no sorting, and brings its drinks.
    let again = s.save_food(food("2026-12-03", "a pint of beer")).unwrap();
    assert_eq!(again.kinds, Some(kinds(&["alcohol"])));
    assert_eq!(again.drinks, Some(2.0));
    // The owner's own kinds stay while the name does…
    let fixed = s
        .save_food(Food {
            kinds: Some(kinds(&["sugary_drinks", "alcohol", "nonsense"])),
            ..again.clone()
        })
        .unwrap();
    assert_eq!(fixed.kinds, Some(kinds(&["sugary_drinks", "alcohol"])));
    let kept = s
        .save_food(Food {
            kinds: None,
            meal: "Drink".into(),
            ..fixed.clone()
        })
        .unwrap();
    assert_eq!(kept.kinds, fixed.kinds);
    // …and a new name waits to be sorted again.
    let renamed = s
        .save_food(Food {
            kinds: None,
            name: "Radler".into(),
            ..fixed
        })
        .unwrap();
    assert_eq!(renamed.kinds, None);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn waiting_food_is_sorted_in_one_call() {
    let (s, dir) = service();
    for name in ["Oats with banana", "Kebab"] {
        s.save_food(Food {
            date: "2026-12-02".into(),
            name: name.into(),
            ..Food::default()
        })
        .unwrap();
    }
    // A failed call leaves everything waiting.
    assert!(s.sort_waiting_foods(|_, _| Err("down".into())).is_err());
    let done = s
        .sort_waiting_foods(|model, prompt| {
            assert_eq!(model, "mistral-small-latest");
            assert!(prompt.contains("1. \"Kebab\"") && prompt.contains("2. \"Oats with banana\""));
            Ok(
                r#"{"items": [{"n": 2, "foods": [{"kinds": ["whole_grains", "fruit"], "drinks": null}]}]}"#
                    .into(),
            )
        })
        .unwrap();
    assert_eq!(done, 1);
    assert_eq!(s.unsorted_foods(10).unwrap(), ["Kebab"]);
    let day = s.food_day("2026-12-02").unwrap();
    assert_eq!(
        day.entries[0].kinds,
        Some(vec!["fruit".to_owned(), "whole_grains".to_owned()])
    );
    s.sort_waiting_foods(|_, _| {
        Ok(r#"{"items": [{"n": 1, "foods": [{"kinds": ["fried"]}]}]}"#.into())
    })
    .unwrap();
    // Nothing waits: the model is not asked.
    assert_eq!(s.sort_waiting_foods(|_, _| unreachable!()), Ok(0));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn a_scan_fills_the_days_weight_but_not_over_the_owners_own() {
    let (s, dir) = service();
    s.save_measurements(MeasurementsDraft {
        date: "2026-10-11".into(),
        values: vec![
            ("Waist".into(), "cm".into(), 98.0),
            ("Weight".into(), "kg".into(), 104.2),
        ],
    })
    .unwrap();
    let scan = |date: &str| Scan {
        date: date.into(),
        device: "InBody580".into(),
        values: [
            ("weight".to_owned(), 103.9),
            ("fat_percent".to_owned(), 24.7),
            ("nonsense".to_owned(), 1.0),
        ]
        .into(),
        ..Scan::default()
    };
    let saved = s.save_scan(scan("2026-10-11"), None).unwrap();
    assert_eq!(saved.values.len(), 2);
    s.save_scan(scan("2026-09-05"), None).unwrap();
    let body = s.body().unwrap();
    let value = |date: &str, kind: &str| {
        body.measurements
            .iter()
            .find(|m| m.date == date && m.kind == kind)
            .map(|m| (m.value, m.source.clone()))
    };
    assert_eq!(
        value("2026-10-11", "Weight"),
        Some((104.2, "manual".into()))
    );
    assert_eq!(value("2026-10-11", "Body fat"), Some((24.7, "scan".into())));
    assert_eq!(value("2026-09-05", "Weight"), Some((103.9, "scan".into())));
    assert_eq!(body.scans.len(), 2);
    assert!(body.kinds.iter().any(|(k, _)| k == "Body fat"));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn pictures_are_kept_as_files_and_checked() {
    let (s, dir) = service();
    let encode = |bytes: &[u8]| Picture {
        mime: "image/png".into(),
        data: base64::engine::general_purpose::STANDARD.encode(bytes),
    };
    let png = b"\x89PNG\r\n\x1a\n-not-really-a-picture";
    let photo = s.add_photo("2026-12-01", "Front", &encode(png)).unwrap();
    assert_eq!(s.photo(&photo.id).unwrap().mime, "image/png");
    assert_eq!(s.body().unwrap().photos.len(), 1);
    assert!(
        s.add_photo("2026-12-01", "Front", &encode(b"<html>"))
            .is_err()
    );
    s.delete_photo(&photo.id).unwrap();
    assert!(s.photo(&photo.id).is_err());
    assert_eq!(
        std::fs::read_dir(dir.join("move-photos")).unwrap().count(),
        0
    );
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn the_reminder_goes_once_a_day_after_days_off() {
    let (s, dir) = service();
    s.save_settings(Settings {
        reminder_after_days: 2,
        reminder_hour: 17,
        ..Settings::default()
    })
    .unwrap();
    s.save_exercise(pull_ups("2026-12-01")).unwrap();
    // Amsterdam is UTC+1 in December: 15:30Z is 16:30, before the hour.
    assert_eq!(s.reminder_due(at("2026-12-04T15:30:00Z")).unwrap(), None);
    let now = at("2026-12-04T16:30:00Z");
    let (title, body) = s.reminder_due(now).unwrap().unwrap();
    assert_eq!(title, "3 days off the gym");
    assert!(body.contains("3 days off the gym"), "{body}");
    assert!(body.contains("1 of 3 this week"), "{body}");
    s.reminder_sent(now).unwrap();
    assert_eq!(s.reminder_due(at("2026-12-04T18:00:00Z")).unwrap(), None);
    // The next day it is due again, unless there was a workout.
    assert!(
        s.reminder_due(at("2026-12-05T16:30:00Z"))
            .unwrap()
            .is_some()
    );
    s.save_exercise(pull_ups("2026-12-05")).unwrap();
    assert_eq!(s.reminder_due(at("2026-12-05T16:30:00Z")).unwrap(), None);
    // One day off is not yet worth a reminder; late evening never is.
    assert_eq!(s.reminder_due(at("2026-12-06T16:30:00Z")).unwrap(), None);
    assert_eq!(s.reminder_due(at("2026-12-09T21:30:00Z")).unwrap(), None);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn a_planned_day_reminds_even_right_after_a_workout_day() {
    let (s, dir) = service();
    // 2026-12-04 is a Friday (5).
    s.save_settings(Settings {
        gym_days: vec![5],
        ..Settings::default()
    })
    .unwrap();
    s.save_exercise(pull_ups("2026-12-03")).unwrap();
    let (title, _) = s.reminder_due(at("2026-12-04T16:30:00Z")).unwrap().unwrap();
    assert_eq!(title, "Gym day");
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn the_layout_is_kept_and_checked() {
    let (s, dir) = service();
    assert_eq!(s.layout().unwrap(), UiLayout::default());
    let mut layout = UiLayout::default();
    layout.page_mut("gym", "Gym", "gym").removed = vec!["gym.progress".into()];
    assert_eq!(s.save_layout(layout.clone()).unwrap(), layout);
    // A tab without a name is refused, and what was stored stays.
    let mut bad = layout.clone();
    bad.tabs[0].name = String::new();
    assert!(s.save_layout(bad).is_err());
    assert_eq!(s.layout().unwrap(), layout);
    // It is kept apart from the settings.
    assert_eq!(s.settings().unwrap(), Settings::default());
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn settings_are_checked() {
    let (s, dir) = service();
    assert_eq!(s.settings().unwrap(), Settings::default());
    assert!(
        s.save_settings(Settings {
            timezone: "Mars/Olympus".into(),
            ..Settings::default()
        })
        .is_err()
    );
    assert!(
        s.save_settings(Settings {
            sessions_per_week: 0,
            ..Settings::default()
        })
        .is_err()
    );
    let saved = s
        .save_settings(Settings {
            gym_days: vec![9, 3, 3, 1],
            ..Settings::default()
        })
        .unwrap();
    assert_eq!(saved.gym_days, vec![1, 3]);
    assert_eq!(s.settings().unwrap(), saved);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn the_food_of_two_weeks_is_judged_against_the_goal() {
    use move_types::{BodyGoal, Sex, Verdict};
    let (s, dir) = service();
    // Nothing known yet: the report says what it misses and judges nothing.
    let bare = s.nutrition("2026-12-07").unwrap();
    assert_eq!(bare.missing.len(), 4);
    assert!(bare.energy.is_none() && bare.nutrients.is_empty() && bare.kinds.is_empty());
    assert_eq!((bare.logged_days, bare.needed_days), (0, 4));

    s.save_settings(Settings {
        sex: Some(Sex::Male),
        birth_year: Some(1996),
        height_cm: Some(180.0),
        goal: BodyGoal::LoseFat,
        ..Settings::default()
    })
    .unwrap();
    assert!(
        s.save_settings(Settings {
            height_cm: Some(18.0),
            ..Settings::default()
        })
        .is_err()
    );
    for (date, kg) in [
        ("2026-11-12", 81.5),
        ("2026-11-23", 80.9),
        ("2026-12-06", 80.0),
    ] {
        s.save_measurements(MeasurementsDraft {
            date: date.into(),
            values: vec![("Weight".into(), "kg".into(), kg)],
        })
        .unwrap();
    }
    let known = s.nutrition("2026-12-07").unwrap();
    assert!(known.missing.is_empty());
    let energy = known.energy.unwrap();
    // 10 × 80 + 6.25 × 180 − 5 × 30 + 5, and three planned sessions.
    assert_eq!((energy.resting, energy.weight_kg), (1780.0, 80.0));
    assert!(energy.activity_from.contains("as planned"));
    assert_eq!(known.nutrients[0].grams, 160.0);
    assert_eq!(known.nutrients[0].eaten, None);
    let weight = known.weight.unwrap();
    assert_eq!(weight.verdict, Verdict::OnTrack);
    assert_eq!(weight.weighings, 3);

    // Five days of food, one of them not sorted and so not counted.
    for (date, name, kinds) in [
        (
            "2026-12-01",
            "Chicken salad",
            Some(vec!["poultry", "vegetables"]),
        ),
        ("2026-12-02", "Chicken salad", None),
        ("2026-12-03", "Cake", Some(vec!["sweets"])),
        ("2026-12-04", "Cake", None),
        ("2026-12-05", "Mystery stew", None),
        ("2026-11-20", "Cake", None),
    ] {
        s.save_food(Food {
            date: date.into(),
            name: name.into(),
            kinds: kinds.map(|k| k.into_iter().map(str::to_owned).collect()),
            ..Food::default()
        })
        .unwrap();
    }
    let judged = s.nutrition("2026-12-07").unwrap();
    assert_eq!(judged.logged_days, 4);
    let of = |kind: &str| judged.kinds.iter().find(|k| k.kind == kind).unwrap();
    // On 2 of 4 logged days: 3.5 days a week.
    assert_eq!(of("vegetables").per_week, 3.5);
    // Sweets on 3.5 days a week, between the 1 that is fine when losing
    // fat and the 6 that score nothing.
    assert_eq!(
        (of("sweets").aim, of("sweets").score, of("sweets").verdict),
        (1.0, 5.0, Verdict::Close)
    );
    assert!(judged.score.is_some());
    assert!(judged.nutrients.iter().all(|n| n.eaten.is_some()));
    assert_eq!(judged.advice.len(), 5);
    // How much of a day's targets its food meets: a portion of sweets is
    // 3 g of protein, 30 g of carbohydrates and 12 g of fat, 240 kcal.
    let met = s.day_pace("2026-12-03", 24).unwrap().met;
    // Against the targets as they were on that day.
    let then = s.nutrition("2026-12-03").unwrap();
    let target = then.energy.as_ref().unwrap().target;
    assert_eq!(
        (met[0].key.as_str(), met[0].eaten, met[0].aim),
        ("energy", 240.0, target)
    );
    assert_eq!(
        (met[1].key.as_str(), met[1].eaten, met[1].aim),
        ("protein", 3.0, then.nutrients[0].grams)
    );
    assert_eq!(met.len(), 5);
    // A day earlier there are too few days to judge the kinds or to give
    // advice by the nutrients, but those still show as an estimate.
    s.delete_food(&s.food_day("2026-12-01").unwrap().entries[0].id)
        .unwrap();
    let few = s.nutrition("2026-12-07").unwrap();
    assert!(few.kinds.is_empty());
    assert!(few.nutrients.iter().all(|n| n.eaten.is_some()));
    assert!(few.advice.len() < judged.advice.len());
    std::fs::remove_dir_all(dir).ok();
}

fn measured(s: &Service, date: &str, kind: &str) -> Option<Measurement> {
    s.body()
        .unwrap()
        .measurements
        .into_iter()
        .find(|m| m.date == date && m.kind == kind)
}

#[test]
fn each_source_keeps_its_own_value_and_the_most_trusted_shows() {
    let (s, dir) = service();
    let scan = s
        .save_scan(
            Scan {
                date: "2026-12-07".into(),
                values: [
                    ("weight".to_owned(), 103.9),
                    ("fat_percent".to_owned(), 24.7),
                ]
                .into(),
                ..Scan::default()
            },
            None,
        )
        .unwrap();
    // The watch measures the same morning; it used to replace the scan.
    let delivery = br#"{"weight": [{"kilograms": 104.4, "time": "2026-12-07T07:20:00+01:00"}],
        "body_fat": [{"percentage": 27.3, "time": "2026-12-07T07:20:00+01:00"}]}"#;
    s.receive_health(delivery, at("2026-12-07T08:00:00Z"))
        .unwrap();
    let fat = measured(&s, "2026-12-07", "Body fat").unwrap();
    assert_eq!((fat.value, fat.source.as_str()), (24.7, "scan"));
    assert_eq!(
        fat.also,
        [OtherSource {
            source: "watch".into(),
            value: 27.3
        }]
    );
    // One weight a day on Today, the scan's.
    let today = s.today("2026-12-07").unwrap();
    assert_eq!(today.weight.unwrap().value, 103.9);

    // By hand beats both, and all three are kept.
    s.save_measurements(MeasurementsDraft {
        date: "2026-12-07".into(),
        values: vec![("Weight".into(), "kg".into(), 104.0)],
    })
    .unwrap();
    let weight = measured(&s, "2026-12-07", "Weight").unwrap();
    assert_eq!((weight.value, weight.source.as_str()), (104.0, "manual"));
    assert_eq!(weight.also.len(), 2);
    assert_eq!(weight.also[0].source, "scan");

    // Removing the one by hand shows the scan again; removing the scan
    // takes its figures along and leaves the watch's.
    s.delete_measurement(&weight.id).unwrap();
    assert_eq!(measured(&s, "2026-12-07", "Weight").unwrap().source, "scan");
    s.delete_scan(&scan.id).unwrap();
    let weight = measured(&s, "2026-12-07", "Weight").unwrap();
    assert_eq!((weight.value, weight.source.as_str()), (104.4, "watch"));
    assert!(weight.also.is_empty());
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn the_phone_sends_in_pieces_and_nothing_counts_twice() {
    let (s, dir) = service();
    let now = at("2026-12-07T12:00:00Z");
    let morning = br#"{"steps": [
        {"count": 1000, "start_time": "2026-12-07T08:00:00+01:00", "end_time": "2026-12-07T08:30:00+01:00",
         "metadata": {"data_origin": "com.sec.android.app.shealth", "id": "s1"}},
        {"count": 600, "start_time": "2026-12-07T08:00:00+01:00", "end_time": "2026-12-07T08:30:00+01:00",
         "metadata": {"data_origin": "com.google.android.apps.fitness", "id": "g1"}}],
      "sleep": [{"session_end_time": "2026-12-07T07:00:00+01:00", "duration_seconds": 27000,
                 "metadata": {"data_origin": "com.sec.android.app.shealth", "id": "n1"}}],
      "resting_heart_rate": [{"bpm": 58, "time": "2026-12-07T07:00:00+01:00"}],
      "weight": [{"kilograms": 104.4, "time": "2026-12-07T07:20:00+01:00", "metadata": {"id": "w1"}}],
      "exercise": [{"type": "EXERCISE_TYPE_WALKING", "start_time": "2026-12-07T08:00:00+01:00",
                    "end_time": "2026-12-07T08:30:00+01:00", "duration_seconds": 1800}]}"#;
    let report = s.receive_health(morning, now).unwrap();
    assert_eq!((report.records, report.sessions, report.days), (5, 1, 1));
    // The same delivery again (a retry) changes nothing.
    s.receive_health(morning, now).unwrap();
    let day = |s: &Service| s.watch(30, "2026-12-07").unwrap().days[0].clone();
    // Two apps counted the same walk: the larger, not the sum.
    assert_eq!(day(&s).steps, Some(1000));
    assert_eq!(day(&s).sleep_minutes, Some(450));
    assert_eq!(day(&s).resting_hr, Some(58));
    assert_eq!(s.watch(30, "2026-12-07").unwrap().sessions.len(), 1);

    // Later the same day: more steps, a second weighing, and the first
    // step record corrected.
    let noon = br#"{"steps": [
        {"count": 2500, "start_time": "2026-12-07T11:00:00+01:00", "end_time": "2026-12-07T11:40:00+01:00",
         "metadata": {"data_origin": "com.sec.android.app.shealth", "id": "s2"}},
        {"count": 1100, "start_time": "2026-12-07T08:00:00+01:00", "end_time": "2026-12-07T08:30:00+01:00",
         "metadata": {"data_origin": "com.sec.android.app.shealth", "id": "s1"}}],
      "weight": [{"kilograms": 103.8, "time": "2026-12-07T12:10:00+01:00", "metadata": {"id": "w2"}}]}"#;
    s.receive_health(noon, now).unwrap();
    assert_eq!(day(&s).steps, Some(3600));
    // The day's weight is the last one taken.
    assert_eq!(measured(&s, "2026-12-07", "Weight").unwrap().value, 103.8);

    // Deleted on the phone: gone here, and the day is worked out again.
    let gone = br#"{"deleted": [{"type": "steps", "id": "s2"}, {"type": "weight", "id": "w2"},
                                {"type": "weight", "id": "w1"}]}"#;
    assert_eq!(s.receive_health(gone, now).unwrap().deleted, 3);
    assert_eq!(day(&s).steps, Some(1100));
    assert!(measured(&s, "2026-12-07", "Weight").is_none());
    let watch = s.watch(30, "2026-12-07").unwrap();
    assert_eq!(watch.received_at.as_deref(), Some("2026-12-07 13:00"));
    assert!(s.receive_health(b"not json", now).is_err());
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn data_from_before_keeps_its_days_and_scans_get_their_figures_back() {
    let dir = std::env::temp_dir().join(format!("move-core-test-{}-v2", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("move.sqlite3");
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch(&format!(
        "{} ALTER TABLE foods ADD COLUMN kinds TEXT; PRAGMA user_version = 2;
         INSERT INTO watch_days VALUES ('2026-12-01', 7000, 410.0, 420, 57);
         INSERT INTO scans (date, device, figures) VALUES ('2026-12-01', 'InBody580', '{{\"weight\": 103.9, \"fat_percent\": 24.7}}');
         -- The watch import after the scan took the scan's place.
         INSERT INTO measurements (date, kind, value, unit, source) VALUES
           ('2026-12-01', 'Weight', 104.5, 'kg', 'watch'), ('2026-12-01', 'Body fat', 24.7, '%', 'scan'),
           ('2026-11-20', 'Waist', 98.0, 'cm', 'manual');",
        include_str!("schema.sql")
    ))
    .unwrap();
    drop(conn);
    let s = Service::open(&path).unwrap();
    let weight = measured(&s, "2026-12-01", "Weight").unwrap();
    assert_eq!((weight.value, weight.source.as_str()), (103.9, "scan"));
    assert_eq!(weight.also[0].value, 104.5);
    assert_eq!(measured(&s, "2026-11-20", "Waist").unwrap().value, 98.0);
    // The phone then sends part of that day: the total from before stays
    // (the larger), and nothing else of the day is lost.
    s.receive_health(
        br#"{"steps": [{"count": 900, "start_time": "2026-12-01T20:00:00+01:00", "end_time": "2026-12-01T20:10:00+01:00"}]}"#,
        at("2026-12-02T10:00:00Z"),
    )
    .unwrap();
    let day = s.watch(30, "2026-12-02").unwrap().days[0].clone();
    assert_eq!(
        (day.steps, day.sleep_minutes, day.resting_hr),
        (Some(7000), Some(420), Some(57))
    );
    assert_eq!(measured(&s, "2026-12-01", "Weight").unwrap().also.len(), 1);
    // Opening it again changes nothing.
    drop(s);
    let s = Service::open(&path).unwrap();
    assert_eq!(s.watch(30, "2026-12-02").unwrap().days.len(), 1);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn the_measuring_reminder_goes_on_its_morning_for_what_is_due() {
    let (s, dir) = service();
    s.save_settings(Settings {
        measure_reminder: true,
        measure_day: 6,
        measure_hour: 8,
        scan_every_weeks: 6,
        ..Settings::default()
    })
    .unwrap();
    // Saturday 2026-12-05, Amsterdam: 06:30 is too early, 08:30 is time.
    assert_eq!(s.measure_reminder_due(at("2026-12-05T05:30:00Z")), Ok(None));
    let (title, body) = s
        .measure_reminder_due(at("2026-12-05T07:30:00Z"))
        .unwrap()
        .unwrap();
    assert_eq!(title, "Measuring day");
    assert!(body.contains("weight and body composition") && body.contains("waist"));
    assert!(body.contains("a body scan"));
    // Not on a Friday, not in the afternoon, and once a day.
    assert_eq!(s.measure_reminder_due(at("2026-12-04T07:30:00Z")), Ok(None));
    assert_eq!(s.measure_reminder_due(at("2026-12-05T13:30:00Z")), Ok(None));
    s.measure_reminder_sent(at("2026-12-05T07:30:00Z")).unwrap();
    assert_eq!(s.measure_reminder_due(at("2026-12-05T08:30:00Z")), Ok(None));

    // A week on, with everything measured: only what is due again.
    s.save_measurements(MeasurementsDraft {
        date: "2026-12-10".into(),
        values: vec![("Waist".into(), "cm".into(), 97.0)],
    })
    .unwrap();
    s.save_scan(
        Scan {
            date: "2026-11-20".into(),
            values: [("weight".to_owned(), 103.9)].into(),
            ..Scan::default()
        },
        None,
    )
    .unwrap();
    let (_, body) = s
        .measure_reminder_due(at("2026-12-12T07:30:00Z"))
        .unwrap()
        .unwrap();
    assert_eq!(
        body,
        "Due today: weight and body composition on the watch, before you eat."
    );
    assert_eq!(s.today("2026-12-12").unwrap().measure_due.len(), 1);
    // Saturday is the day to say so; on a Friday it only shows as due.
    assert!(s.today("2026-12-12").unwrap().measure_today);
    let friday = s.today("2026-12-11").unwrap();
    assert!(!friday.measure_today && !friday.measure_due.is_empty());
    // The watch weighed this morning: nothing is due, nothing is sent.
    s.receive_health(
        br#"{"weight": [{"kilograms": 103.2, "time": "2026-12-12T07:00:00+01:00"}]}"#,
        at("2026-12-12T07:00:00Z"),
    )
    .unwrap();
    assert_eq!(s.measure_reminder_due(at("2026-12-12T07:30:00Z")), Ok(None));
    assert!(!s.today("2026-12-12").unwrap().measure_today);
    // Six weeks after the scan it is due again, with its date.
    let due = s.today("2027-01-02").unwrap().measure_due;
    assert!(due.contains(&"A body scan (the last was on 2026-11-20)".to_owned()));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn the_days_pace_is_measured_against_a_usual_day() {
    let (s, dir) = service();
    let eat = |date: &str, name: &str, kinds: &[&str], at: Option<&str>| {
        let food = s
            .save_food(Food {
                date: date.into(),
                name: name.into(),
                kinds: Some(kinds.iter().map(|k| (*k).to_owned()).collect()),
                ..Food::default()
            })
            .unwrap();
        // Written down at `at` (UTC), or before entries had a time.
        s.conn()
            .execute(
                "UPDATE foods SET logged_at = ?2 WHERE id = ?1",
                params![food.id, at],
            )
            .unwrap();
    };
    // Four usual days, logged as they went: oats in the morning, chicken
    // and rice at 19:00 Amsterdam time.
    for day in 1..=4 {
        let date = format!("2026-12-0{day}");
        eat(
            &date,
            "oats",
            &["whole_grains"],
            Some(&format!("{date}T07:00:00Z")),
        );
        eat(
            &date,
            "chicken and rice",
            &["poultry", "refined_grains"],
            Some(&format!("{date}T18:00:00Z")),
        );
    }
    // Nothing yet today: no entries, and nothing to change.
    let empty = s.day_pace("2026-12-05", 9).unwrap();
    assert_eq!((empty.entries, empty.so_far), (0, Some(0.0)));
    assert!(empty.changes.is_empty());

    // The same breakfast and a doughnut by noon: more than usual so far,
    // and dinner is still to come.
    eat(
        "2026-12-05",
        "oats",
        &["whole_grains"],
        Some("2026-12-05T07:00:00Z"),
    );
    eat(
        "2026-12-05",
        "doughnut",
        &["sweets", "fried"],
        Some("2026-12-05T10:00:00Z"),
    );
    let noon = s.day_pace("2026-12-05", 12).unwrap();
    assert_eq!(noon.entries, 2);
    assert!(
        noon.so_far.unwrap() > 40.0 && noon.ends.unwrap() > 110.0,
        "{noon:?}"
    );
    // No weight course yet: no kilocalories, no verdict.
    assert_eq!((noon.ends_kcal, noon.verdict), (None, None));
    assert_eq!(
        noon.changes,
        [
            "Swap the fried food for something baked or grilled (doughnut).",
            "Swap the sweets for fruit or yoghurt (doughnut).",
            "Add vegetables to a meal.",
            "Add a protein: fish, poultry, eggs, dairy or beans.",
        ]
    );
    // Once the day is over nothing more is expected.
    let done = s.day_pace("2026-12-05", 24).unwrap();
    assert_eq!(done.ends, done.so_far);

    // A day filled in afterwards has no pace to learn from, but still
    // counts as a usual day.
    eat(
        "2026-12-06",
        "pizza",
        &["refined_grains", "dairy", "fried"],
        Some("2026-12-08T09:00:00Z"),
    );
    assert!(s.day_pace("2026-12-07", 12).unwrap().ends.is_some());
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn a_session_the_watch_saw_counts_without_a_log() {
    let (s, dir) = service();
    s.save_settings(Settings {
        gym_days: vec![1],
        ..Settings::default()
    })
    .unwrap();
    s.save_exercise(pull_ups("2026-12-01")).unwrap();
    // Monday the 7th: trained (the watch recorded it), never written down.
    // The walk the same week is not training.
    s.receive_health(
        br#"{"exercise": [
            {"type": "EXERCISE_TYPE_STRENGTH_TRAINING", "start_time": "2026-12-07T18:00:00+01:00", "end_time": "2026-12-07T19:05:00+01:00"},
            {"type": "EXERCISE_TYPE_WALKING", "start_time": "2026-12-06T10:00:00+01:00", "end_time": "2026-12-06T11:00:00+01:00"},
            {"type": "EXERCISE_TYPE_STRENGTH_TRAINING", "start_time": "2026-12-05T10:00:00+01:00", "end_time": "2026-12-05T10:05:00+01:00"}]}"#,
        at("2026-12-07T19:00:00Z"),
    )
    .unwrap();
    let today = s.today("2026-12-07").unwrap();
    assert_eq!(today.days_since_gym, Some(0));
    assert_eq!(today.week_sessions, 1);
    assert_eq!(today.unlogged.as_ref().unwrap().kind, "Strength training");
    // A planned day, but the watch saw the session: no "are you going?".
    assert_eq!(reminder_text(&today, 2), None);
    // The day before, only the walk (and five minutes that do not count).
    let sunday = s.today("2026-12-06").unwrap();
    assert_eq!((sunday.days_since_gym, sunday.unlogged), (Some(5), None));
    // Once logged, there is nothing unlogged to point at.
    s.save_exercise(pull_ups("2026-12-07")).unwrap();
    let today = s.today("2026-12-07").unwrap();
    assert_eq!((today.week_sessions, today.unlogged), (1, None));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn one_odd_weighing_does_not_move_the_targets() {
    use move_types::{BodyGoal, Sex};
    let (s, dir) = service();
    s.save_settings(Settings {
        sex: Some(Sex::Male),
        birth_year: Some(1990),
        height_cm: Some(185.0),
        goal: BodyGoal::LoseFat,
        ..Settings::default()
    })
    .unwrap();
    let weigh = |date: &str, kg: f64| {
        s.save_measurements(MeasurementsDraft {
            date: date.into(),
            values: vec![("Weight".into(), "kg".into(), kg)],
        })
        .unwrap();
    };
    // Four weeks of losing 0.4 kg a week, weighed twice a week.
    for (i, date) in [
        "2026-11-09",
        "2026-11-12",
        "2026-11-16",
        "2026-11-19",
        "2026-11-23",
        "2026-11-26",
        "2026-11-30",
        "2026-12-03",
    ]
    .iter()
    .enumerate()
    {
        weigh(date, 104.0 - 0.2 * i as f64);
    }
    let steady = s.nutrition("2026-12-06").unwrap();
    // Then a morning after a big salty dinner: two kilograms of water.
    weigh("2026-12-06", 104.6);
    let after = s.nutrition("2026-12-06").unwrap();
    let (before, now) = (steady.energy.unwrap(), after.energy.unwrap());
    // The weight the targets use is the middle of the week's, so the
    // energy to eat hardly moves, and the course is still down.
    assert!((now.weight_kg - before.weight_kg).abs() <= 0.2, "{now:?}");
    assert!((now.target - before.target).abs() <= 10.0);
    let (was, is) = (steady.weight.unwrap(), after.weight.unwrap());
    assert_eq!(was.per_week, -0.4);
    assert!((is.per_week - was.per_week).abs() <= 0.1, "{is:?}");
    assert_eq!(is.verdict, was.verdict);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn a_line_is_cut_into_foods_with_their_amounts() {
    let (s, dir) = service();
    let log = |name: &str| {
        s.save_food(Food {
            date: "2026-12-07".into(),
            meal: "Dinner".into(),
            name: name.into(),
            ..Food::default()
        })
        .unwrap()
    };
    log("oats with a banana, then chicken curry with rice and two beers");
    log("9g of chocolate");
    // An entry from before lines were cut: sorted as one, not looked at.
    let old = log("pizza and a salad, later ice cream");
    s.conn()
        .execute(
            "UPDATE foods SET kinds = '[\"refined_grains\"]', parted = 0 WHERE id = ?1",
            [&old.id],
        )
        .unwrap();
    // And one the owner sorted by hand: theirs, never touched.
    s.save_food(Food {
        date: "2026-12-07".into(),
        name: "kefir and berries".into(),
        kinds: Some(vec!["dairy".into()]),
        ..Food::default()
    })
    .unwrap();
    assert_eq!(s.unsorted_foods(10).unwrap().len(), 3);
    let done = s
        .sort_waiting_foods(|_, prompt| {
            assert!(!prompt.contains("kefir"));
            Ok(r#"{"items": [
                {"n": 3, "foods": [
                    {"food": "Oats", "dish": "Oats with banana", "kinds": ["whole_grains"]},
                    {"food": "Banana", "amount": 1, "unit": "piece", "grams": 120, "dish": "Oats with banana", "kinds": ["fruit"]},
                    {"food": "Chicken curry", "dish": "Chicken curry with rice", "kinds": ["poultry", "vegetables"]},
                    {"food": "Rice", "dish": "Chicken curry with rice", "kinds": ["refined_grains"]},
                    {"food": "Beer", "amount": 2, "unit": "glass", "grams": 500, "kinds": ["alcohol"], "drinks": 2}]},
                {"n": 2, "foods": [{"food": "Chocolate", "amount": 9, "unit": "g", "grams": 9, "kinds": ["sweets"]}]},
                {"n": 1, "foods": [
                    {"food": "Pizza", "kinds": ["refined_grains", "cheese", "fried"]},
                    {"food": "Salad", "kinds": ["vegetables"]},
                    {"food": "Ice cream", "kinds": ["sweets"]}]}
            ]}"#
            .into())
        })
        .unwrap();
    assert_eq!(done, 3);
    let day = s.food_day("2026-12-07").unwrap();
    let names: Vec<&str> = day.entries.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Oats",
            "Banana",
            "Chicken curry",
            "Rice",
            "Beer",
            "Chocolate",
            "Pizza",
            "Salad",
            "Ice cream",
            "kefir and berries"
        ]
    );
    assert!(
        day.entries
            .iter()
            .all(|f| f.kinds.is_some() && f.meal != "Lunch")
    );
    let of = |name: &str| day.entries.iter().find(|f| f.name == name).unwrap();
    // The line is gone; the food has its amount, and counts by it: 9 g of
    // a 50 g portion of sweets.
    let chocolate = of("Chocolate");
    assert_eq!(
        (chocolate.amount, chocolate.unit.as_str(), chocolate.grams),
        (Some(9.0), "g", Some(9.0))
    );
    assert_eq!(chocolate.portions, 0.18);
    assert_eq!(of("Banana").portions, 0.92);
    // No amount written: one portion of each kind.
    assert_eq!(of("Chicken curry").portions, 2.0);
    assert_eq!(of("Chicken curry").dish, "Chicken curry with rice");
    assert_eq!((of("Beer").drinks, of("Beer").portions), (Some(2.0), 2.0));
    assert_eq!(day.drinks, 2.0);
    // What was typed is remembered on each food.
    let typed: String = s
        .conn()
        .query_row("SELECT typed FROM foods WHERE name = 'Beer'", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert!(typed.starts_with("oats with a banana, then"));
    let typed: String = s
        .conn()
        .query_row(
            "SELECT typed FROM foods WHERE name = 'Chocolate'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(typed, "9g of chocolate");
    // Everything has been looked at: the model is not asked again.
    assert_eq!(s.sort_waiting_foods(|_, _| unreachable!()), Ok(0));

    // What the day is made of, and its score.
    let mix = |kind: &str| day.mix.iter().find(|k| k.kind == kind).map(|k| k.portions);
    assert_eq!(mix("sweets"), Some(1.18));
    assert_eq!(mix("vegetables"), Some(2.0));
    assert_eq!(mix("water"), None);
    let shares = day.shares.unwrap();
    assert!(
        (shares.protein + shares.carbs + shares.fat + shares.alcohol - 100.0).abs() <= 2.0,
        "{shares:?}"
    );
    let score = day.score.clone().unwrap();
    let part = |key: &str| score.parts.iter().find(|p| p.key == key).unwrap().clone();
    assert_eq!(
        (part("vegetables").points, part("vegetables").max),
        (15.0, 15.0)
    );
    assert_eq!(part("fruit").detail, "0.9 of 2 portions");
    // Two drinks: half of the alcohol's points are gone.
    assert_eq!(part("alcohol").points, 2.5);
    // No weight yet, so no targets: the energy is left out, the protein
    // counts by the portion, and what is left is brought to 100.
    assert!(score.parts.iter().all(|p| p.key != "energy"));
    assert!(part("protein").detail.ends_with("of 3 portions"));
    let sum = |of: fn(&move_types::ScorePart) -> f64| score.parts.iter().map(of).sum::<f64>();
    assert_eq!(sum(|p| p.max), 80.0);
    assert_eq!(
        score.score,
        (sum(|p| p.points) / 80.0 * 100.0).round() as u32
    );
    let last = day.history.last().unwrap();
    assert_eq!(last.score, Some(score.score));
    assert_eq!(last.kinds.len(), last.portions.len());
    // The foods of the two weeks, the most eaten first.
    assert_eq!(day.foods.len(), 10);
    assert!(day.foods.iter().all(|f| f.times == 1));
    assert_eq!(day.foods[0].name, "Pizza");

    // A dish is logged again whole, with one tap.
    let dishes: Vec<(&str, usize)> = day
        .dishes
        .iter()
        .map(|d| (d.name.as_str(), d.items.len()))
        .collect();
    assert_eq!(
        dishes,
        [("Chicken curry with rice", 2), ("Oats with banana", 2)]
    );
    assert_eq!(
        s.log_dish("oats with banana", "2026-12-08", "Breakfast"),
        Ok(2)
    );
    let next = s.food_day("2026-12-08").unwrap();
    assert_eq!(next.entries.len(), 2);
    assert!(
        next.entries
            .iter()
            .all(|f| f.meal == "Breakfast" && f.dish == "Oats with banana")
    );
    assert_eq!(next.entries[1].grams, Some(120.0));
    assert_eq!(next.unsorted, 0);
    assert!(s.log_dish("Nothing", "2026-12-08", "").is_err());

    // Logged again by name: the amount of last time, and by the piece
    // what a piece weighed.
    let again = log("banana");
    assert_eq!((again.amount, again.grams), (Some(1.0), Some(120.0)));
    let two = s
        .save_food(Food {
            amount: Some(2.0),
            unit: "piece".into(),
            ..again
        })
        .unwrap();
    assert_eq!((two.grams, two.portions), (Some(240.0), 1.85));
    assert!(
        s.save_food(Food {
            unit: "ladle".into(),
            ..two
        })
        .is_err()
    );
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn foods_are_named_in_english_whatever_was_typed() {
    let (s, dir) = service();
    let log = |name: &str| {
        s.save_food(Food {
            date: "2026-12-07".into(),
            meal: "Snack".into(),
            name: name.into(),
            ..Food::default()
        })
        .unwrap()
    };
    // Logged before names were English: sorted, in Dutch, two of them
    // one plate.
    for (name, dish) in [
        ("Mandarijn", ""),
        ("mandarijn", ""),
        ("Donker brood", "Donker brood met zalm"),
        ("Zalm", "Donker brood met zalm"),
        ("Hamburger", ""),
    ] {
        let food = log(name);
        s.conn()
            .execute(
                "UPDATE foods SET kinds = '[\"fruit\"]', parted = 1, dish = ?2 WHERE id = ?1",
                params![food.id, dish],
            )
            .unwrap();
    }
    // A new one waits to be cut, and is not this pass's to name.
    log("een appel");
    let named = s
        .english_waiting_foods(|_, prompt| {
            assert!(prompt.contains("1. \"Hamburger\"") && !prompt.contains("appel"));
            assert!(prompt.contains("5. \"Donker brood met zalm\""));
            // The hamburger gets no answer: it stays, and is not asked again.
            Ok(r#"{"items": [
                {"n": 2, "english": "Salmon"},
                {"n": 3, "english": "Dark bread"}, {"n": 4, "english": "Mandarin"},
                {"n": 5, "english": "Dark bread with salmon"}]}"#
                .into())
        })
        .unwrap();
    assert_eq!(named, 4);
    let day = s.food_day("2026-12-07").unwrap();
    let names: Vec<&str> = day.entries.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Mandarin",
            "Mandarin",
            "Dark bread",
            "Salmon",
            "Hamburger",
            "een appel"
        ]
    );
    assert_eq!(day.entries[2].dish, "Dark bread with salmon");
    assert_eq!(day.entries[3].dish, "Dark bread with salmon");
    assert_eq!(day.dishes[0].name, "Dark bread with salmon");
    // Nothing is asked twice.
    assert_eq!(s.english_waiting_foods(|_, _| unreachable!()), Ok(0));
    // What was typed is kept, and typing it again is the same food at
    // once: nothing waits.
    let again = log("MANDARIJN");
    assert_eq!(again.name, "Mandarin");
    assert!(again.kinds.is_some());
    // A new line is named in English by the cut itself.
    s.sort_waiting_foods(|_, _| {
        Ok(r#"{"items": [{"n": 1, "foods": [
            {"food": "Apple", "amount": 1, "unit": "piece", "grams": 150, "kinds": ["fruit"]}]}]}"#
            .into())
    })
    .unwrap();
    assert_eq!(s.english_waiting_foods(|_, _| unreachable!()), Ok(0));
    let apple = log("een appel");
    assert_eq!((apple.name.as_str(), apple.amount), ("Apple", Some(1.0)));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn a_looked_up_product_gives_the_packs_figures() {
    let (s, dir) = service();
    let pack = move_types::Product {
        source: "off".into(),
        code: "8700000000017".into(),
        name: "Pindakaas naturel".into(),
        brand: "Albert Heijn".into(),
        kcal: Some(643.0),
        protein: Some(23.0),
        carbs: Some(10.0),
        fat: Some(55.0),
        fibre: Some(7.8),
        serving_g: Some(15.0),
        ..move_types::Product::default()
    };
    // Two portions weigh what the pack calls a serving, twice.
    let first = s
        .save_food(Food {
            date: "2026-12-07".into(),
            meal: "Breakfast".into(),
            name: "Pindakaas".into(),
            amount: Some(2.0),
            unit: "portion".into(),
            kinds: Some(vec!["nuts".into()]),
            product: Some(pack.clone()),
            ..Food::default()
        })
        .unwrap();
    assert_eq!((first.grams, first.kcal), (Some(30.0), Some(193.0)));
    // Logged again by its name alone, it is the same product.
    let again = s
        .save_food(Food {
            date: "2026-12-08".into(),
            name: "pindakaas".into(),
            amount: Some(20.0),
            unit: "g".into(),
            ..Food::default()
        })
        .unwrap();
    assert_eq!(again.product, Some(pack.clone()));
    assert_eq!(again.kcal, Some(129.0));
    let day = s.food_day("2026-12-08").unwrap();
    assert_eq!(day.entries[0].product, Some(pack.clone()));
    assert_eq!(day.entries[0].kcal, Some(129.0));
    // What it gives is the pack's, not a standard portion of nuts.
    let eaten = nutrition::eaten(&day.entries);
    assert!((eaten.protein - 4.6).abs() < 1e-9 && (eaten.fat - 11.0).abs() < 1e-9);
    // Changed without its product, it is a food by its kinds again.
    let plain = s
        .save_food(Food {
            product: None,
            ..again
        })
        .unwrap();
    // Its kilocalories are then about what its kinds give.
    assert_eq!(plain.kcal_about, Some(nutrition::of(&plain).kcal().round()));
    assert_eq!((plain.product, plain.kcal), (None, None));
    assert_eq!(again.kcal_about, None);
    // The search finds what was picked before, by name or brand.
    assert_eq!(s.known_products("PINDA").unwrap(), vec![pack.clone()]);
    assert_eq!(s.known_products("heijn").unwrap(), vec![pack.clone()]);
    assert!(s.known_products("skyr").unwrap().is_empty());
    // A product from nowhere known is refused.
    assert!(
        s.save_food(Food {
            date: "2026-12-08".into(),
            name: "Skyr".into(),
            product: Some(move_types::Product {
                source: "elsewhere".into(),
                ..pack
            }),
            ..Food::default()
        })
        .is_err()
    );
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn a_line_naming_a_shop_is_not_the_food_it_was_from_another_shop() {
    let (s, dir) = service();
    let line = "mozzarella salademaaltijd from lidl";
    let log = |date: &str| {
        s.save_food(Food {
            date: date.into(),
            meal: "Lunch".into(),
            name: line.into(),
            ..Food::default()
        })
        .unwrap()
    };
    let pack = |code: &str, brand: &str, shops: &str, pack_g: Option<f64>| move_types::Product {
        source: "off".into(),
        code: code.into(),
        name: "Maaltijdsalade mozzarella".into(),
        brand: brand.into(),
        kcal: Some(120.0),
        serving_g: Some(100.0),
        pack_g,
        shops: shops.into(),
        ..move_types::Product::default()
    };
    // Sorted before shops were kept: no shop, no amount, and matched to
    // another shop's pack.
    log("2026-12-06");
    s.sort_waiting_foods(|_, _| {
        Ok(r#"{"items": [{"n": 1, "foods": [
            {"food": "Mozzarella meal salad", "kinds": ["vegetables", "cheese"],
             "shop": "Maaltijdsalade mozzarella"}]}]}"#
            .to_owned())
    })
    .unwrap();
    s.match_food(
        "Mozzarella meal salad",
        Some(&pack("11", "Albert Heijn", "Albert Heijn", Some(450.0))),
    )
    .unwrap();
    // The same line again waits to be sorted, instead of being that food.
    let again = log("2026-12-08");
    assert_eq!(again.name, line);
    assert_eq!(again.product, None);
    assert_eq!(s.unsorted_foods(10).unwrap(), [line]);
    // A ready meal with no amount is its pack; a pack whose label does
    // not say what it weighs weighs what such a pack was estimated to.
    s.sort_waiting_foods(|_, prompt| {
        assert!(prompt.contains("\"ready\""));
        Ok(r#"{"items": [{"n": 1, "foods": [
            {"food": "Mozzarella meal salad", "amount": null, "unit": null, "grams": 400,
             "kinds": ["vegetables", "cheese"], "shop": "Maaltijdsalade mozzarella",
             "store": "Lidl", "ready": true}]}]}"#
            .to_owned())
    })
    .unwrap();
    assert_eq!(s.unmatched_foods(10).unwrap()[0].store, "Lidl");
    s.match_food(
        "Mozzarella meal salad",
        Some(&pack("21", "Chef Select", "Lidl", None)),
    )
    .unwrap();
    let foods = s.food_day("2026-12-08").unwrap().entries;
    assert_eq!(foods.len(), 1);
    assert_eq!(
        (foods[0].amount, foods[0].unit.as_str()),
        (Some(1.0), "pack")
    );
    assert_eq!(foods[0].grams, Some(400.0));
    assert_eq!(foods[0].product.as_ref().unwrap().code, "21");
    // Typed once more, it is the Lidl food, with nothing to ask.
    let third = log("2026-12-09");
    assert_eq!(third.name, "Mozzarella meal salad");
    assert_eq!(third.product.as_ref().unwrap().code, "21");
    assert_eq!(third.grams, Some(400.0));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn a_food_no_database_has_is_looked_up_on_the_web_once() {
    let (s, dir) = service();
    let log = |date: &str| {
        s.save_food(Food {
            date: date.into(),
            meal: "Lunch".into(),
            name: "mozzarella salademaaltijd from lidl".into(),
            ..Food::default()
        })
        .unwrap()
    };
    log("2026-12-08");
    s.sort_waiting_foods(|_, _| {
        Ok(r#"{"items": [{"n": 1, "foods": [
            {"food": "Mozzarella meal salad", "kinds": ["vegetables", "cheese"],
             "shop": "Maaltijdsalade mozzarella", "store": "Lidl", "ready": true}]}]}"#
            .to_owned())
    })
    .unwrap();
    // Nothing waits for the web before the databases were tried.
    assert_eq!(s.estimate_waiting_foods(|_, _| unreachable!()).unwrap(), 0);
    // Bought at Lidl, another shop's own pack is not offered: nothing is
    // left to pick from, and the model is not asked.
    let other = move_types::Product {
        source: "off".into(),
        code: "11".into(),
        name: "Maaltijdsalade tomaat mozzarella".into(),
        brand: "Albert Heijn".into(),
        kcal: Some(113.0),
        ..move_types::Product::default()
    };
    let matched = s
        .match_waiting_products(&[], |_| Ok(vec![other.clone()]), |_, _| unreachable!())
        .unwrap();
    assert_eq!(matched, 0);
    let done = s
        .estimate_waiting_foods(|_, prompt| {
            assert!(prompt.contains(
                "1. \"Mozzarella meal salad\", typed as \"mozzarella salademaaltijd from lidl\", \
                 in a shop \"Maaltijdsalade mozzarella\", bought at \"Lidl\""
            ));
            // Words around the object, as a model that searched answers.
            Ok(r#"Here it is: {"foods": [{"n": 1, "name": "Chef Select Maaltijdsalade mozzarella",
                "kcal": 120, "protein": 6.5, "carbs": 9, "fat": 6, "fibre": 1.5, "portion_g": 400,
                "source": "https://www.lidl.nl/p/chef-select-maaltijdsalade/p100"}]} (source above)"#
                .to_owned())
        })
        .unwrap();
    assert_eq!(done, 1);
    let foods = s.food_day("2026-12-08").unwrap().entries;
    let product = foods[0].product.as_ref().unwrap();
    assert_eq!(
        (product.source.as_str(), product.brand.as_str()),
        ("web", "lidl.nl")
    );
    assert_eq!(product.name, "Chef Select Maaltijdsalade mozzarella");
    // One pack weighs the estimate's portion, and counts by it.
    assert_eq!((foods[0].amount, foods[0].grams), (Some(1.0), Some(400.0)));
    assert_eq!(foods[0].kcal, Some(480.0));
    // Not asked again; the same line again is the same food and figures.
    assert_eq!(s.estimate_waiting_foods(|_, _| unreachable!()).unwrap(), 0);
    let again = log("2026-12-09");
    assert_eq!(again.product.as_ref().unwrap().source, "web");
    assert_eq!(again.kcal, Some(480.0));
    // An estimate is not offered as a pack to pick for another food.
    assert!(
        s.known_products("maaltijdsalade mozzarella")
            .unwrap()
            .is_empty()
    );
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn a_food_the_web_says_nothing_of_stays_without_and_is_not_asked_again() {
    let (s, dir) = service();
    s.save_food(Food {
        date: "2026-12-08".into(),
        meal: "Dinner".into(),
        name: "Grandmother's stew".into(),
        kinds: Some(vec!["red_meat".into()]),
        ..Food::default()
    })
    .unwrap();
    s.match_food("Grandmother's stew", None).unwrap();
    assert_eq!(s.unfound_foods(10).unwrap().len(), 1);
    // Figures that cannot be (no energy) are no estimate.
    let done = s
        .estimate_waiting_foods(|_, _| {
            Ok(r#"{"foods": [{"n": 1, "name": "Stew", "kcal": null, "protein": 400}]}"#.to_owned())
        })
        .unwrap();
    assert_eq!(done, 0);
    assert!(s.unfound_foods(10).unwrap().is_empty());
    assert_eq!(s.food_day("2026-12-08").unwrap().entries[0].product, None);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn a_ready_meal_from_a_shop_is_looked_for_in_that_shop_and_weighs_its_pack() {
    let (s, dir) = service();
    s.save_food(Food {
        date: "2026-12-07".into(),
        meal: "Lunch".into(),
        name: "mozzarella salademaaltijd from lidl".into(),
        ..Food::default()
    })
    .unwrap();
    s.sort_waiting_foods(|_, prompt| {
        assert!(prompt.contains("\"store\"") && prompt.contains("Albert Heijn, Jumbo, Lidl"));
        Ok(r#"{"items": [{"n": 1, "foods": [
            {"food": "Mozzarella meal salad", "amount": 1, "unit": "pack", "grams": 350,
             "kinds": ["vegetables", "cheese"], "shop": "Maaltijdsalade mozzarella", "store": "lidl"}]}]}"#
            .to_owned())
    })
    .unwrap();
    assert_eq!(
        s.unmatched_foods(10).unwrap(),
        [crate::Unmatched {
            name: "Mozzarella meal salad".into(),
            kinds: vec!["vegetables".into(), "cheese".into()],
            shop: "Maaltijdsalade mozzarella".into(),
            store: "Lidl".into(),
        }]
    );
    let salad = |code: &str, brand: &str, shops: &str, pack_g: f64| move_types::Product {
        source: "off".into(),
        code: code.into(),
        name: "Maaltijdsalade mozzarella".into(),
        brand: brand.into(),
        kcal: Some(120.0),
        protein: Some(6.0),
        serving_g: Some(100.0),
        pack_g: Some(pack_g),
        shops: shops.into(),
        ..move_types::Product::default()
    };
    let searched = std::cell::RefCell::new(Vec::new());
    let find = |query: &str| {
        searched.borrow_mut().push(query.to_owned());
        Ok(if query.contains("stores:\"Lidl\"") {
            vec![salad("21", "Chef Select", "Lidl", 400.0)]
        } else {
            vec![
                salad("22", "Bonduelle", "Jumbo", 450.0),
                salad("21", "Chef Select", "Lidl", 400.0),
            ]
        })
    };
    let matched = s
        .match_waiting_products(&["Lidl", "Albert Heijn"], find, |_, prompt| {
            // The shop's own pack first, each product once, and the shops
            // the owner goes to.
            assert!(prompt.contains(
                "1. \"Mozzarella meal salad\" (vegetables, cheese), bought at \"Lidl\"\n   \
                 1) \"Maaltijdsalade mozzarella\" | a pack of \"Chef Select\", sold at \"Lidl\""
            ));
            assert!(prompt.contains("2) \"Maaltijdsalade mozzarella\" | a pack of \"Bonduelle\""));
            assert!(!prompt.contains("3) "));
            assert!(prompt.contains("shops for food at Lidl, Albert Heijn"));
            Ok(r#"{"picks": [{"n": 1, "pick": 1}]}"#.to_owned())
        })
        .unwrap();
    assert_eq!(matched, 1);
    let searched = searched.borrow();
    assert_eq!(searched.len(), 2);
    assert!(searched[0].starts_with(
        "maaltijdsalade mozzarella (stores:\"Lidl\" OR stores:\"lidl\" OR brands:\"xx:lidl\""
    ));
    assert_eq!(
        searched[1],
        "maaltijdsalade mozzarella countries:\"en:netherlands\""
    );
    // The whole pack weighs what its label says, not the guess, and
    // gives the label's energy.
    let day = s.food_day("2026-12-07").unwrap();
    let food = &day.entries[0];
    assert_eq!(food.product.as_ref().map(|p| p.code.as_str()), Some("21"));
    assert_eq!((food.grams, food.kcal), (Some(400.0), Some(480.0)));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn a_cut_food_gets_its_product_by_itself_and_a_correction_stays() {
    let (s, dir) = service();
    let line = |date: &str, name: &str| Food {
        date: date.into(),
        meal: "Breakfast".into(),
        name: name.into(),
        ..Food::default()
    };
    s.save_food(line(
        "2026-12-07",
        "1 portion of skyr, a slice of bread and mum's soup",
    ))
    .unwrap();
    s.sort_waiting_foods(|_, _| {
        Ok(r#"{"items": [{"n": 1, "foods": [
            {"food": "Skyr", "amount": 1, "unit": "portion", "grams": null, "kinds": ["dairy"], "shop": "Skyr naturel"},
            {"food": "Bread", "amount": 1, "unit": "slice", "grams": 35, "kinds": ["whole_grains"], "shop": "Volkoren brood"},
            {"food": "Soup", "kinds": ["vegetables"], "shop": null}]}]}"#
            .to_owned())
    })
    .unwrap();
    let skyr = |code: &str, name: &str| move_types::Product {
        source: "off".into(),
        code: code.into(),
        name: name.into(),
        brand: "Arla".into(),
        kcal: Some(60.0),
        protein: Some(10.0),
        carbs: Some(4.0),
        fat: Some(0.2),
        serving_g: Some(150.0),
        ..move_types::Product::default()
    };
    let searched = std::cell::RefCell::new(Vec::new());
    let find = |query: &str| {
        searched.borrow_mut().push(query.to_owned());
        Ok(if query.starts_with("skyr") {
            vec![skyr("11", "Skyr aardbei"), skyr("12", "Skyr naturel")]
        } else {
            Vec::new()
        })
    };
    // The soup is no shop's and the bread is not found: only the skyr is
    // put to the model, which takes the plain one.
    let matched = s
        .match_waiting_products(&[], find, |_, prompt| {
            assert!(
                prompt.contains("1. \"Skyr\" (dairy)") && prompt.contains("2) \"Skyr naturel\"")
            );
            assert!(!prompt.contains("(whole_grains)") && !prompt.contains("Soup"));
            Ok(r#"{"picks": [{"n": 1, "pick": 2}]}"#.to_owned())
        })
        .unwrap();
    assert_eq!(matched, 1);
    assert_eq!(
        *searched.borrow(),
        [
            "volkoren brood countries:\"en:netherlands\"",
            "skyr naturel countries:\"en:netherlands\""
        ]
    );
    let day = s.food_day("2026-12-07").unwrap();
    let of = |name: &str| day.entries.iter().find(|f| f.name == name).unwrap().clone();
    // A portion without a weight weighs the pack's serving.
    assert_eq!(of("Skyr").product, Some(skyr("12", "Skyr naturel")));
    assert_eq!(
        (of("Skyr").grams, of("Skyr").kcal),
        (Some(150.0), Some(90.0))
    );
    assert_eq!((of("Bread").product, of("Bread").grams), (None, Some(35.0)));
    // Everything was looked for once; nothing is asked again.
    assert_eq!(s.unmatched_foods(10).unwrap(), []);
    let again = s
        .match_waiting_products(
            &[],
            |_| panic!("searched again"),
            |_, _| panic!("asked again"),
        )
        .unwrap();
    assert_eq!(again, 0);
    // The owner takes the product off: it stays off, also the next time.
    s.save_food(Food {
        product: None,
        ..of("Skyr")
    })
    .unwrap();
    let next = s
        .save_food(Food {
            kinds: Some(vec!["dairy".into()]),
            ..line("2026-12-08", "Skyr")
        })
        .unwrap();
    assert_eq!(next.product, None);
    assert_eq!(s.unmatched_foods(10).unwrap(), []);
    // A search that fails leaves the food to be looked for later.
    s.save_food(Food {
        kinds: Some(vec!["nuts".into()]),
        ..line("2026-12-08", "Pindakaas")
    })
    .unwrap();
    assert!(
        s.match_waiting_products(&[], |_| Err("down".into()), |_, _| panic!("asked"))
            .is_err()
    );
    assert_eq!(s.unmatched_foods(10).unwrap().len(), 1);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn foods_written_in_english_take_the_dutch_tables_figures_and_weights() {
    let (s, dir) = service();
    let tables = dir.join("food-tables");
    std::fs::create_dir_all(&tables).unwrap();
    // Nothing there yet: nothing is loaded, and no source is named.
    assert_eq!(s.load_food_tables(&tables).unwrap(), None);
    assert!(s.food_day("2026-12-07").unwrap().credits.is_empty());
    std::fs::write(
        tables.join("NEVO2025_v9.0.csv"),
        "\"NEVO-versie/NEVO-version\"|\"NEVO-code\"|\"Voedingsmiddelnaam/Dutch food name\"|\"Engelse naam/Food name\"|\"Synoniem\"|\"ENERCC (kcal)\"|\"PROT (g)\"|\"FAT (g)\"|\"CHO (g)\"|\"FIBT (g)\"\n\
         NEVO-Online 2025 9.0|84|Ei kippen- gekookt gem|Egg whole chicken av boiled|Kippeneieren gekookt|\"128\"|\"12,3\"|\"8,8\"|\"0\"|\"0\"\n\
         NEVO-Online 2025 9.0|151|Banaan|Banana|Bananen|\"92\"|\"1,1\"|\"0,3\"|\"20\"|\"1,9\"\n\
         NEVO-Online 2025 9.0|665|Banaan bak- rijp rauw|Plantain ripe raw||\"138\"|\"1,3\"|\"0\"|\"32\"|\"2,3\"\n",
    )
    .unwrap();
    // Not the table itself: left alone.
    std::fs::write(tables.join("NEVO2025_v9.0_Details.csv"), "nothing").unwrap();
    std::fs::write(
        tables.join("portie-maten-05.csv"),
        "\"Productnaam\";\"NEVO-code\";\"NEVO-naam\";\"Maat\";\"Hoeveelheid\";\"Eenheid\";\"Maat-Toelichting\"\r\n\
         \"Ei kippen- gekookt gem\";\"84\";\"Ei kippen- gekookt gem\";\"stuks\";\"50\";\"gram\";\"\"\r\n\
         \"Banaan\";\"151\";\"Banaan\";\"stuks middel (zonder schil)\";\"130\";\"gram\";\"\"\r\n",
    )
    .unwrap();
    std::fs::write(tables.join("portie-version.txt"), "2026/2.0\n").unwrap();
    assert_eq!(s.load_food_tables(&tables).unwrap(), Some((3, 2)));
    // Read once; again only when a file changes.
    assert_eq!(s.load_food_tables(&tables).unwrap(), None);
    // Found by the Dutch name, the English name or a synonym; the plain
    // food before the special one.
    let names = |query: &str| -> Vec<String> {
        s.known_products(query)
            .unwrap()
            .into_iter()
            .map(|p| p.name)
            .collect()
    };
    assert_eq!(names("banaan"), ["Banaan", "Banaan bak- rijp rauw"]);
    assert_eq!(names("Banana"), ["Banaan"]);
    assert_eq!(names("eieren"), ["Ei kippen- gekookt gem"]);
    assert_eq!(names("gekookt ei"), ["Ei kippen- gekookt gem"]);
    assert!(names("x").is_empty());

    s.save_food(Food {
        date: "2026-12-07".into(),
        meal: "Breakfast".into(),
        name: "2 eggs and a banana".into(),
        ..Food::default()
    })
    .unwrap();
    s.sort_waiting_foods(|_, _| {
        Ok(r#"{"items": [{"n": 1, "foods": [
            {"food": "Eggs", "amount": 2, "unit": "piece", "grams": 120, "kinds": ["eggs"], "shop": "Eieren"},
            {"food": "Banana", "amount": 1, "unit": "piece", "grams": 120, "kinds": ["fruit"], "shop": "Banaan"}]}]}"#
            .to_owned())
    })
    .unwrap();
    let matched = s
        .match_waiting_products(
            &[],
            |_| Ok(Vec::new()),
            |_, prompt| {
                assert!(prompt.contains(
                    "1) \"Banaan\" | the general food, from the Dutch food table | 92 kcal"
                ));
                Ok(r#"{"picks": [{"n": 1, "pick": 1}, {"n": 2, "pick": 1}]}"#.to_owned())
            },
        )
        .unwrap();
    assert_eq!(matched, 2);
    let day = s.food_day("2026-12-07").unwrap();
    let of = |name: &str| day.entries.iter().find(|f| f.name == name).unwrap().clone();
    // Two pieces weigh what Portie-online says, not the model's guess,
    // and give what NEVO says.
    let eggs = of("Eggs");
    assert_eq!(eggs.product.as_ref().unwrap().source, "nevo");
    assert_eq!((eggs.grams, eggs.kcal), (Some(100.0), Some(128.0)));
    assert_eq!(
        (of("Banana").grams, of("Banana").kcal),
        (Some(130.0), Some(120.0))
    );
    assert_eq!(
        day.credits,
        [
            "Based on data from NEVO online version 2025/9.0, RIVM, Bilthoven and other data sources",
            "Portie-online versie 2026/2.0, RIVM, Bilthoven"
        ]
    );
    // Logged again by hand with another count, it is weighed the same way.
    let three = s
        .save_food(Food {
            date: "2026-12-08".into(),
            name: "Eggs".into(),
            amount: Some(3.0),
            unit: "piece".into(),
            ..Food::default()
        })
        .unwrap();
    assert_eq!((three.grams, three.kcal), (Some(150.0), Some(192.0)));
    // A food of the table is the table's own, whatever was sent with it.
    let sent = Product {
        source: "nevo".into(),
        code: "151".into(),
        name: "Something else".into(),
        kcal: Some(1.0),
        ..Product::default()
    };
    let banana = s
        .save_food(Food {
            date: "2026-12-08".into(),
            name: "Fruit".into(),
            amount: Some(2.0),
            unit: "piece".into(),
            product: Some(sent.clone()),
            ..Food::default()
        })
        .unwrap();
    assert_eq!(banana.product.as_ref().unwrap().name, "Banaan");
    assert_eq!((banana.grams, banana.kcal), (Some(260.0), Some(239.0)));
    let unknown = s.save_food(Food {
        date: "2026-12-08".into(),
        name: "Fruit".into(),
        product: Some(Product {
            code: "999999".into(),
            ..sent
        }),
        ..Food::default()
    });
    assert!(unknown.unwrap_err().contains("not in the Dutch food table"));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn what_was_logged_before_is_cut_again_and_the_watch_gets_its_names() {
    let dir = std::env::temp_dir().join(format!("move-core-test-{}-v5", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("move.sqlite3");
    // The data as version 5 left it.
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch(&format!(
        "{} ALTER TABLE foods ADD COLUMN kinds TEXT;
         ALTER TABLE foods ADD COLUMN logged_at TEXT;
         ALTER TABLE foods ADD COLUMN parted INTEGER NOT NULL DEFAULT 0;
         ALTER TABLE foods ADD COLUMN typed TEXT;
         CREATE TABLE measurements_by_source (id INTEGER PRIMARY KEY);
         CREATE TABLE watch_records (kind TEXT NOT NULL, start_ms INTEGER NOT NULL, origin TEXT NOT NULL,
            date TEXT NOT NULL, value REAL NOT NULL, hc_id TEXT, PRIMARY KEY (kind, start_ms, origin));
         INSERT INTO foods (date, meal, name, kinds, parted, typed) VALUES
           ('2026-12-06', 'Snack', '9g of chocolate', '[\"sweets\"]', 1, NULL),
           ('2026-12-06', 'Dinner', 'two beers', '[\"alcohol\"]', 1, 'pasta, then two beers');
         INSERT INTO watch_days VALUES ('2026-12-06', 9128, 510.0, 431, 56);
         INSERT INTO watch_sessions VALUES (1, '2026-12-06', 'Exercise (type 79)', 45),
           (2, '2026-12-06', 'Exercise (type 8)', 30), (3, '2026-12-05', 'Exercise (type 12)', 30),
           (4, '2026-12-05', 'Strength training', 60);
         PRAGMA user_version = 5;",
        include_str!("schema.sql")
    ))
    .unwrap();
    drop(conn);
    let s = Service::open(&path).unwrap();
    // The foods wait to be cut into foods with amounts, kinds kept.
    assert_eq!(s.food_day("2026-12-06").unwrap().unsorted, 2);
    s.sort_waiting_foods(|_, _| {
        Ok(r#"{"items": [
            {"n": 1, "foods": [{"food": "Beer", "amount": 2, "unit": "glass", "grams": 500, "kinds": ["alcohol"], "drinks": 2}]},
            {"n": 2, "foods": [{"food": "Chocolate", "amount": 9, "unit": "g", "grams": 9, "kinds": ["sweets", "nuts"]}]}
        ]}"#
        .into())
    })
    .unwrap();
    let day = s.food_day("2026-12-06").unwrap();
    assert_eq!(day.unsorted, 0);
    let chocolate = &day.entries[0];
    assert_eq!(
        (
            chocolate.name.as_str(),
            chocolate.amount,
            chocolate.portions
        ),
        ("Chocolate", Some(9.0), 0.18)
    );
    // The kinds it had stay.
    assert_eq!(chocolate.kinds, Some(vec!["sweets".to_owned()]));
    assert_eq!(day.entries[1].name, "Beer");
    let typed: String = s
        .conn()
        .query_row("SELECT typed FROM foods WHERE name = 'Beer'", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(typed, "pasta, then two beers");

    // The watch's sessions have their names, and a walk is not training.
    let watch = s.watch(30, "2026-12-07").unwrap();
    let kinds: Vec<&str> = watch.sessions.iter().map(|w| w.kind.as_str()).collect();
    assert_eq!(
        kinds,
        [
            "Strength training",
            "Exercise (type 12)",
            "Biking",
            "Walking"
        ]
    );
    assert_eq!(watch.days[0].steps, Some(9128));
    assert_eq!(watch.weeks.len(), 12);
    let week = watch.weeks.last().unwrap();
    assert_eq!((week.start.as_str(), week.sessions), ("2026-12-07", 0));
    let before = &watch.weeks[10];
    assert_eq!((before.start.as_str(), before.sessions), ("2026-11-30", 4));
    assert_eq!(before.kinds[0], ("Strength training".to_owned(), 60));
    assert_eq!(before.kinds[1], ("Walking".to_owned(), 45));
    let today = s.today("2026-12-06").unwrap();
    assert_eq!((today.days_since_gym, today.week_sessions), (Some(0), 2));
    drop(s);
    // Opening it again changes nothing.
    let s = Service::open(&path).unwrap();
    assert_eq!(s.food_day("2026-12-06").unwrap().unsorted, 0);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn the_watch_days_keep_stages_distance_and_what_a_session_was() {
    let (s, dir) = service();
    let now = at("2026-12-07T12:00:00Z");
    let night = br#"{"sleep": [{"session_end_time": "2026-12-07T07:00:00+01:00", "duration_seconds": 25200,
            "metadata": {"data_origin": "shealth", "id": "n1"},
            "stages": [{"stage": "DEEP", "duration_seconds": 5400}, {"stage": "REM", "duration_seconds": 5400},
                       {"stage": "LIGHT", "duration_seconds": 13200}, {"stage": "AWAKE", "duration_seconds": 1200}]}],
        "distance": [{"meters": 5230, "start_time": "2026-12-07T08:00:00+01:00", "end_time": "2026-12-07T09:00:00+01:00"}],
        "heart_rate_variability": [{"rmssd_millis": 44, "time": "2026-12-07T03:00:00+01:00"},
                                   {"rmssd_millis": 52, "time": "2026-12-07T04:00:00+01:00"}],
        "exercise": [{"type": 56, "start_time": "2026-12-07T10:00:00+01:00", "end_time": "2026-12-07T10:42:00+01:00",
                      "distance_meters": 7100, "avg_heart_rate_bpm": 152, "max_heart_rate_bpm": 178}]}"#;
    s.receive_health(night, now).unwrap();
    s.receive_health(night, now).unwrap();
    let watch = s.watch(30, "2026-12-07").unwrap();
    let day = &watch.days[0];
    assert_eq!(
        (
            day.deep_minutes,
            day.rem_minutes,
            day.light_minutes,
            day.awake_minutes
        ),
        (Some(90), Some(90), Some(220), Some(20))
    );
    assert_eq!((day.distance_km, day.hrv_ms), (Some(5.23), Some(48.0)));
    let run = &watch.sessions[0];
    assert_eq!((run.kind.as_str(), run.minutes), ("Running", 42));
    assert_eq!(
        (run.distance_km, run.avg_hr, run.max_hr),
        (Some(7.1), Some(152), Some(178))
    );
    assert_eq!(
        watch.weeks.last().unwrap().kinds,
        [("Running".to_owned(), 42)]
    );
    // The night deleted on the phone takes its stages with it.
    s.receive_health(br#"{"deleted": [{"type": "sleep", "id": "n1"}]}"#, now)
        .unwrap();
    let day = s.watch(30, "2026-12-07").unwrap().days[0].clone();
    assert_eq!((day.sleep_minutes, day.deep_minutes), (None, None));
    assert_eq!(day.distance_km, Some(5.23));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn what_to_have_next_comes_from_the_clock_the_targets_and_the_owners_own_food() {
    use move_types::{BodyGoal, PickTag, Sex};
    let (s, dir) = service();
    s.save_settings(Settings {
        sex: Some(Sex::Male),
        birth_year: Some(1996),
        height_cm: Some(180.0),
        goal: BodyGoal::LoseFat,
        ..Settings::default()
    })
    .unwrap();
    s.save_measurements(MeasurementsDraft {
        date: "2026-12-06".into(),
        values: vec![("Weight".into(), "kg".into(), 80.0)],
    })
    .unwrap();
    let skyr = move_types::Product {
        source: "off".into(),
        code: "5700000000011".into(),
        name: "Skyr naturel".into(),
        brand: "Arla".into(),
        kcal: Some(63.0),
        protein: Some(11.0),
        carbs: Some(4.0),
        fat: Some(0.2),
        fibre: Some(0.0),
        ..move_types::Product::default()
    };
    // Written down at `hour` UTC, an hour behind Amsterdam in winter.
    let eat = |date: &str, hour: u8, meal: &str, name: &str, grams: Option<f64>, kinds: &[&str]| {
        let food = s
            .save_food(Food {
                date: date.into(),
                meal: meal.into(),
                name: name.into(),
                amount: grams,
                unit: grams.map(|_| "g".to_owned()).unwrap_or_default(),
                kinds: Some(kinds.iter().map(|k| (*k).to_owned()).collect()),
                product: (name == "Skyr").then(|| skyr.clone()),
                ..Food::default()
            })
            .unwrap();
        s.conn()
            .execute(
                "UPDATE foods SET logged_at = ?2 WHERE id = ?1",
                params![food.id, format!("{date}T{hour:02}:00:00Z")],
            )
            .unwrap();
    };
    // A week of the same day: oats at seven, a sandwich at one, skyr in
    // the afternoon, chicken with rice at eight in the evening.
    for day in 1..=6 {
        let date = format!("2026-12-0{day}");
        eat(&date, 6, "Breakfast", "Oats", Some(60.0), &["whole_grains"]);
        eat(
            &date,
            12,
            "Lunch",
            "Cheese sandwich",
            None,
            &["whole_grains", "cheese"],
        );
        eat(&date, 14, "Snack", "Skyr", Some(200.0), &["dairy"]);
        eat(
            &date,
            19,
            "Dinner",
            "Chicken with rice",
            None,
            &["poultry", "refined_grains"],
        );
    }
    // Once, a while ago: nuts as a snack, cookies too, and a glass of milk.
    eat("2026-11-20", 14, "Snack", "Walnuts", Some(25.0), &["nuts"]);
    eat("2026-11-20", 15, "Snack", "Cookies", None, &["sweets"]);
    eat("2026-12-05", 9, "Drink", "Milk", Some(250.0), &["dairy"]);

    // Monday morning, nothing eaten: breakfast, at the owner's own hour.
    let morning = s.next_meal("2026-12-07", 6).unwrap();
    assert_eq!(
        (morning.meal.as_str(), morning.around),
        ("Breakfast", Some(7))
    );
    assert_eq!(morning.then, Some(("Lunch".to_owned(), 13)));
    let of = |next: &move_types::NextMeal, key: &str| {
        let left = next.left.iter().find(|l| l.key == key).unwrap();
        (left.had, left.aim)
    };
    // 2 g of protein per kilogram to lose fat, none of it eaten yet, and
    // a third of it is breakfast's.
    assert_eq!(of(&morning, "protein"), (0.0, 160.0));
    assert_eq!(of(&morning, "fluid"), (0.0, 1.5));
    assert_eq!(morning.aim_protein, Some(50.0));
    // Oats every morning is a habit: they come last, behind the owner's
    // snacks, which fit any hour. Dinner is not offered for breakfast.
    let eats: Vec<&str> = morning
        .picks
        .iter()
        .filter(|p| !p.drink)
        .map(|p| p.food.name.as_str())
        .collect();
    assert_eq!(eats, ["Walnuts", "Skyr", "Oats"]);
    assert!(
        morning
            .picks
            .iter()
            .all(|p| p.drink || p.food.meal == "Breakfast")
    );
    assert!(
        morning
            .habit
            .as_ref()
            .is_some_and(|h| h.name == "Oats" && h.times == 6)
    );
    // The glass of milk is offered to drink, under the meal it was.
    let milk = morning.picks.iter().find(|p| p.drink).unwrap();
    assert_eq!(
        (milk.food.name.as_str(), milk.food.meal.as_str()),
        ("Milk", "Drink")
    );

    // Breakfast and lunch logged; at three dinner is hours off: a snack.
    eat(
        "2026-12-07",
        6,
        "Breakfast",
        "Oats",
        Some(60.0),
        &["whole_grains"],
    );
    eat(
        "2026-12-07",
        12,
        "Lunch",
        "Cheese sandwich",
        None,
        &["whole_grains", "cheese"],
    );
    let snack = s.next_meal("2026-12-07", 15).unwrap();
    assert_eq!((snack.meal.as_str(), snack.around), ("Snack", None));
    assert_eq!(snack.then, Some(("Dinner".to_owned(), 20)));
    // Skyr at six snacks of seven: a habit, so the walnuts not had since November
    // come first and the skyr last. The cookies are never offered.
    let habit = snack.habit.clone().unwrap();
    assert_eq!((habit.name.as_str(), habit.times, habit.of), ("Skyr", 6, 7));
    let eats: Vec<&move_types::MealPick> = snack.picks.iter().filter(|p| !p.drink).collect();
    assert_eq!(eats[0].food.name, "Walnuts");
    assert_eq!(
        (eats[0].tag, eats[0].why.as_str()),
        (PickTag::Change, "Not since Fri 20 Nov")
    );
    let last = eats.last().unwrap();
    assert_eq!(
        (last.food.name.as_str(), last.tag),
        ("Skyr", PickTag::Usual)
    );
    // 200 g of it by its pack: 22 g of protein in 126 kcal.
    assert_eq!((last.gives.protein, last.gives.kcal), (22.0, 126.0));
    assert_eq!(
        last.food.product.as_ref().map(|p| p.code.as_str()),
        Some("5700000000011")
    );
    assert!(snack.picks.iter().all(|p| p.food.name != "Cookies"));
    // A snack before one more meal carries two sevenths of what is left.
    let (had, aim) = of(&snack, "protein");
    assert!(had > 0.0 && had < aim);
    assert_eq!(
        snack.aim_protein,
        Some(30.0_f64.min(((aim - had) * 0.4 / 1.4 / 5.0).round() * 5.0))
    );
    assert!(!snack.done);

    // The nutritionist: one question for the ideas; the food table has
    // nothing for them here, so no second one. Kept until the day changes.
    let asked = std::cell::Cell::new(0);
    let ask = |system: &str, _: &str, prompt: &str, _: f64| {
        asked.set(asked.get() + 1);
        assert_eq!(system, coach::SYSTEM);
        assert!(prompt.contains("Next comes a snack; dinner is usually around 20:00."));
        assert!(prompt.contains(r#"They had "Skyr" at 6 of their last 7 of this meal"#));
        Ok(r#"{"note": "Let this snack carry protein, so dinner can stay light.",
               "ideas": [
                 {"food": "Cottage cheese", "amount": 200, "unit": "g", "kinds": ["dairy"],
                  "shop": "Hüttenkäse", "why": "Protein without much energy"},
                 {"food": "Walnuts", "amount": 25, "unit": "g", "kinds": ["nuts"], "why": "Already offered"},
                 {"food": "Buttermilk", "amount": 250, "unit": "ml", "kinds": ["dairy"], "drink": true,
                  "shop": "Karnemelk", "why": "Light and filling"}
               ]}"#
            .to_owned())
    };
    let advice = s.meal_advice("2026-12-07", 15, ask).unwrap();
    assert_eq!(
        advice.note,
        "Let this snack carry protein, so dinner can stay light."
    );
    let names: Vec<&str> = advice.picks.iter().map(|p| p.food.name.as_str()).collect();
    assert_eq!(names, ["Cottage cheese", "Buttermilk"]);
    let cottage = &advice.picks[0];
    assert_eq!(
        (cottage.tag, cottage.food.meal.as_str()),
        (PickTag::Idea, "Snack")
    );
    // No product: a standard portion of dairy is 200 g with 9 g of protein.
    assert_eq!(
        (cottage.food.grams, cottage.gives.protein),
        (Some(200.0), 9.0)
    );
    assert!(advice.picks[1].drink && advice.picks[1].food.meal == "Drink");
    assert_eq!(s.meal_advice("2026-12-07", 15, ask).unwrap(), advice);
    assert_eq!(asked.get(), 1);
    // An idea is logged as any food is.
    let logged = s.save_food(cottage.food.clone()).unwrap();
    assert_eq!((logged.meal.as_str(), logged.grams), ("Snack", Some(200.0)));
    // The log changed: asked again; and a model that is down is an error
    // the page can show, with the owner's own picks unharmed.
    assert!(
        s.meal_advice("2026-12-07", 15, |_, _, _, _| Err("down".into()))
            .is_err()
    );
    assert!(!s.next_meal("2026-12-07", 15).unwrap().picks.is_empty());

    // After dinner, with the protein in: nothing more to eat.
    eat(
        "2026-12-07",
        19,
        "Dinner",
        "Chicken with rice",
        None,
        &["poultry", "refined_grains"],
    );
    eat(
        "2026-12-07",
        20,
        "Snack",
        "Shake",
        None,
        &["protein_supplement"],
    );
    for _ in 0..4 {
        eat(
            "2026-12-07",
            20,
            "Dinner",
            "Chicken breast",
            Some(150.0),
            &["poultry"],
        );
    }
    let night = s.next_meal("2026-12-07", 22).unwrap();
    assert_eq!((night.meal.as_str(), night.then.clone()), ("Snack", None));
    assert!(
        night.done && night.picks.iter().all(|p| p.drink),
        "{night:?}"
    );
    assert_eq!(
        s.meal_advice("2026-12-07", 22, |_, _, _, _| panic!("not asked"))
            .unwrap(),
        move_types::MealAdvice::default()
    );
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn an_idea_takes_its_figures_from_the_dutch_table_when_a_food_of_it_is_picked() {
    use move_types::PickTag;
    let (s, dir) = service();
    let tables = dir.join("food-tables");
    std::fs::create_dir_all(&tables).unwrap();
    std::fs::write(
        tables.join("NEVO2025_v9.0.csv"),
        "\"NEVO-versie/NEVO-version\"|\"NEVO-code\"|\"Voedingsmiddelnaam/Dutch food name\"|\"Engelse naam/Food name\"|\"Synoniem\"|\"ENERCC (kcal)\"|\"PROT (g)\"|\"FAT (g)\"|\"CHO (g)\"|\"FIBT (g)\"\n\
         NEVO-Online 2025 9.0|300|Kwark mager|Quark low fat||\"57\"|\"9,5\"|\"0,2\"|\"4\"|\"0\"\n\
         NEVO-Online 2025 9.0|301|Kwark vol|Quark full fat||\"125\"|\"7,5\"|\"8,8\"|\"3,5\"|\"0\"\n",
    )
    .unwrap();
    assert_eq!(s.load_food_tables(&tables).unwrap(), Some((2, 0)));
    let ideas = r#"{"note": "", "ideas": [
        {"food": "Low-fat quark", "amount": 250, "unit": "g", "kinds": ["dairy"], "shop": "Magere kwark", "why": "Protein without much energy"},
        {"food": "Lentil soup", "amount": 300, "unit": "g", "kinds": ["legumes", "vegetables"], "shop": "Linzensoep", "why": "Beans and fibre"}]}"#;
    let asked = std::cell::RefCell::new(Vec::new());
    let ask = |pick: &'static str| {
        let asked = &asked;
        move |system: &str, _: &str, prompt: &str, temperature: f64| {
            asked.borrow_mut().push(temperature);
            if system == coach::SYSTEM {
                return Ok(ideas.to_owned());
            }
            // Only the idea the table has foods for is asked about.
            assert_eq!(system, products::PICK_SYSTEM);
            assert!(prompt.contains("Kwark mager") && !prompt.contains("Lentil"));
            if pick.is_empty() {
                Err("down".to_owned())
            } else {
                Ok(pick.to_owned())
            }
        }
    };
    let advice = s
        .meal_advice("2026-12-07", 15, ask(r#"{"picks": [{"n": 1, "pick": 2}]}"#))
        .unwrap();
    // The ideas with some freedom, the pick with none.
    assert_eq!(*asked.borrow(), [coach::TEMPERATURE, 0.0]);
    let quark = &advice.picks[0];
    assert_eq!(quark.tag, PickTag::Idea);
    assert_eq!(
        quark.food.product.as_ref().map(|p| p.name.as_str()),
        Some("Kwark mager")
    );
    // 250 g of the table's food: 24 g of protein in 143 kcal, not the 11 g
    // a standard portion of dairy would say.
    assert_eq!((quark.gives.protein, quark.gives.kcal), (24.0, 143.0));
    assert_eq!(advice.picks[1].food.product, None);
    assert_eq!(advice.picks[1].gives.fibre, 14.0);
    // Logged, it is that food of the table.
    let logged = s.save_food(quark.food.clone()).unwrap();
    assert_eq!((logged.grams, logged.kcal), (Some(250.0), Some(143.0)));

    // Without the pick the idea still stands, on its kinds alone.
    s.delete_food(&logged.id).unwrap();
    s.save_food(Food {
        date: "2026-12-07".into(),
        name: "Tea".into(),
        kinds: Some(vec!["coffee_tea".into()]),
        ..Food::default()
    })
    .unwrap();
    let rough = s.meal_advice("2026-12-07", 15, ask("")).unwrap();
    assert_eq!(rough.picks[0].food.product, None);
    assert_eq!(rough.picks[0].gives.protein, 11.0);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn an_amount_typed_in_its_own_field_gets_its_weight() {
    let (s, dir) = service();
    for (amount, unit) in [(3.0, "slice"), (1.0, "slice"), (40.0, "g")] {
        s.save_food(Food {
            date: "2026-12-07".into(),
            name: "Rye bread".into(),
            amount: Some(amount),
            unit: unit.into(),
            ..Food::default()
        })
        .unwrap();
    }
    s.sort_waiting_foods(|_, prompt| {
        // The newest without a weight stands for the name.
        assert!(prompt.contains("1. \"Rye bread, 1 slice\""));
        Ok(
            r#"{"items": [{"n": 1, "foods": [{"food": "Rye bread", "amount": 1, "unit": "slice",
            "grams": 45, "kinds": ["whole_grains"]}]}]}"#
                .into(),
        )
    })
    .unwrap();
    let grams: Vec<Option<f64>> = s
        .food_day("2026-12-07")
        .unwrap()
        .entries
        .iter()
        .map(|f| f.grams)
        .collect();
    assert_eq!(grams, [Some(135.0), Some(45.0), Some(40.0)]);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn a_food_without_an_amount_weighs_a_usual_portion_and_keeps_it() {
    let (s, dir) = service();
    let log = |date: &str, name: &str| {
        s.save_food(Food {
            date: date.into(),
            meal: "Lunch".into(),
            name: name.into(),
            ..Food::default()
        })
        .unwrap()
    };
    log("2026-12-07", "a sandwich with chicken, and a kapsalon");
    s.sort_waiting_foods(|_, prompt| {
        assert!(prompt.contains("is four (bread, chicken breast, avocado, mayonnaise)"));
        Ok(r#"{"items": [{"n": 1, "foods": [
            {"food": "White bread", "grams": 100, "dish": "Chicken sandwich", "kinds": ["refined_grains"], "shop": "Wit brood"},
            {"food": "Chicken breast", "grams": 60, "dish": "Chicken sandwich", "kinds": ["poultry"], "shop": "Kipfilet"},
            {"food": "Kapsalon", "kinds": ["fried", "red_meat"], "shop": null}]}]}"#
            .into())
    })
    .unwrap();
    let chicken = Product {
        source: "off".into(),
        code: "31".into(),
        name: "Kipfilet".into(),
        kcal: Some(110.0),
        protein: Some(24.0),
        carbs: Some(0.0),
        fat: Some(1.5),
        serving_g: Some(125.0),
        ..Product::default()
    };
    s.match_food("Chicken breast", Some(&chicken)).unwrap();
    s.match_food("Kapsalon", None).unwrap();
    s.estimate_waiting_foods(|_, _| {
        Ok(
            r#"{"foods": [{"n": 1, "kcal": 200, "protein": 10, "carbs": 15, "fat": 11,
            "portion_g": 600}]}"#
                .into(),
        )
    })
    .unwrap();
    let day = s.food_day("2026-12-07").unwrap();
    let of = |name: &str| day.entries.iter().find(|f| f.name == name).unwrap().clone();
    // What goes on a sandwich, not the pack's serving; no amount is
    // claimed, and the energy is said to be an estimate.
    let filling = of("Chicken breast");
    assert_eq!((filling.amount, filling.grams), (None, Some(60.0)));
    assert_eq!((filling.kcal, filling.kcal_about), (None, Some(66.0)));
    assert_eq!(of("Kapsalon").kcal_about, Some(1200.0));
    // Logged again without an amount it weighs, and gives, the same.
    let again = log("2026-12-08", "Kapsalon");
    assert_eq!((again.grams, again.kcal_about), (Some(600.0), Some(1200.0)));
    // The day's total is the sum of what its foods show.
    let gives = day.history.last().unwrap().gives.unwrap();
    // Each food carries what it gives, and they add up to the day.
    let each: f64 = day
        .entries
        .iter()
        .filter_map(|f| f.gives)
        .map(|g| g.kcal)
        .sum();
    assert!((each - gives.kcal).abs() <= day.entries.len() as f64);
    let shown: f64 = day
        .entries
        .iter()
        .filter_map(|f| f.kcal.or(f.kcal_about))
        .sum();
    assert!((gives.kcal - shown).abs() <= 2.0, "{} {shown}", gives.kcal);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn a_dish_no_shop_sells_is_looked_for_in_the_dutch_table_but_not_a_restaurants() {
    let (s, dir) = service();
    s.conn()
        .execute(
            "INSERT INTO products (p_source, p_code, p_name, p_brand, p_kcal, p_seen, p_search)
             VALUES ('nevo', '7', 'Lasagne bolognese', '', 150, '', 'lasagne bolognese lasagna')",
            [],
        )
        .unwrap();
    s.save_food(Food {
        date: "2026-12-07".into(),
        name: "lasagna, and one from Vapiano".into(),
        ..Food::default()
    })
    .unwrap();
    s.sort_waiting_foods(|_, _| {
        Ok(r#"{"items": [{"n": 1, "foods": [
            {"food": "Lasagna", "grams": 350, "kinds": ["refined_grains"], "shop": null},
            {"food": "Lasagna Vapiano", "grams": 400, "kinds": ["refined_grains"], "shop": null, "store": "Vapiano"}]}]}"#
            .into())
    })
    .unwrap();
    let matched = s
        .match_waiting_products(
            &[],
            |_| unreachable!("no shop sells it"),
            |_, prompt| {
                assert!(prompt.contains("1. \"Lasagna\"") && !prompt.contains("Vapiano"));
                Ok(r#"{"picks": [{"n": 1, "pick": 1}]}"#.into())
            },
        )
        .unwrap();
    assert_eq!(matched, 1);
    let left = s.unfound_foods(10).unwrap();
    assert_eq!((left.len(), left[0].store.as_str()), (1, "Vapiano"));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn what_was_logged_without_a_weight_is_weighed_once_and_nothing_else_changes() {
    let (s, dir) = service();
    let log = |name: &str, amount: Option<f64>, unit: &str| {
        s.save_food(Food {
            date: "2026-12-06".into(),
            name: name.into(),
            kinds: Some(vec!["fruit".into()]),
            amount,
            unit: unit.into(),
            ..Food::default()
        })
        .unwrap()
    };
    log("Melon", None, "");
    log("Mango", Some(2.0), "slice");
    log("Grapes", Some(80.0), "g");
    // A failed call leaves them to be asked about again.
    assert!(s.weigh_waiting_foods(|_, _| Err("down".into())).is_err());
    let asked = s
        .weigh_waiting_foods(|_, prompt| {
            assert!(prompt.contains("1. \"Mango\", amount \"2 slices\""));
            assert!(prompt.contains("2. \"Melon\"") && !prompt.contains("Grapes"));
            Ok(r#"{"items": [{"n": 1, "grams": 90}, {"n": 2, "grams": 150}, {"n": 3, "grams": 7}]}"#.into())
        })
        .unwrap();
    assert_eq!(asked, 2);
    let foods = s.food_day("2026-12-06").unwrap().entries;
    let seen: Vec<_> = foods
        .iter()
        .map(|f| (f.name.as_str(), f.amount, f.grams))
        .collect();
    assert_eq!(
        seen,
        [
            ("Melon", None, Some(150.0)),
            ("Mango", Some(2.0), Some(90.0)),
            ("Grapes", Some(80.0), Some(80.0))
        ]
    );
    // Asked once, also about what the model could not say.
    log("Something", None, "");
    s.weigh_waiting_foods(|_, _| Ok(r#"{"items": [{"n": 1, "grams": null}]}"#.into()))
        .unwrap();
    assert_eq!(s.weigh_waiting_foods(|_, _| unreachable!()), Ok(0));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn a_teaspoon_saved_as_a_tablespoon_is_put_right() {
    let dir = std::env::temp_dir().join(format!("move-core-test-{}-v8", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("move.sqlite3");
    drop(Service::open(&path).unwrap());
    // The data as version 8 left it.
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch(
        "ALTER TABLE foods DROP COLUMN weighed; PRAGMA user_version = 8;
         INSERT INTO foods (date, name, kinds, parted, typed, amount, unit, grams) VALUES
           ('2026-12-06', 'Sugar', '[\"sweets\"]', 1, 'coffee with 1 tsp sugar', 1, 'spoon', 15),
           ('2026-12-06', 'Honey', '[\"sweets\"]', 1, '1 el honing', 1, 'spoon', 20),
           ('2026-12-06', 'Oil', '[\"oils\"]', 1, '1 tl zout en 1 el olie', 1, 'spoon', 14);",
    )
    .unwrap();
    drop(conn);
    let s = Service::open(&path).unwrap();
    let foods = s.food_day("2026-12-06").unwrap().entries;
    let seen: Vec<_> = foods.iter().map(|f| (f.unit.as_str(), f.grams)).collect();
    // The one that could be either is left as it is.
    assert_eq!(
        seen,
        [
            ("teaspoon", None),
            ("spoon", Some(20.0)),
            ("spoon", Some(14.0))
        ]
    );
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn a_jars_size_and_a_whole_plates_figures_are_put_right_in_what_was_saved() {
    let dir = std::env::temp_dir().join(format!("move-core-test-{}-v8b", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("move.sqlite3");
    drop(Service::open(&path).unwrap());
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch(
        "ALTER TABLE foods DROP COLUMN weighed; PRAGMA user_version = 8;
         INSERT INTO products (p_source, p_code, p_name, p_kcal, p_serving_g, p_seen, p_search) VALUES
           ('web', 'w1', 'Chicken leg with potatoes and vegetables', 140, 450, '', ''),
           ('web', 'w2', 'Subway sandwich', 250, 220, '', ''), ('off', '3', 'Kipfilet', 110, 125, '', '');
         INSERT INTO foods (date, name, kinds, parted, typed, amount, unit, grams, line,
                            product_source, product_code, product_checked) VALUES
           ('2026-12-06', 'Mustard', '[\"sauces\"]', 1, 'mustard 300 ml', 300, 'ml', 300, NULL, NULL, NULL, 2),
           ('2026-12-06', 'Vegetables', '[\"vegetables\"]', 1, 'chicken, vegetables', NULL, '', 450, 1, 'web', 'w1', 2),
           ('2026-12-06', 'Chicken', '[\"poultry\"]', 1, 'chicken, vegetables', 100, 'g', 100, 1, 'off', '3', 1),
           ('2026-12-06', 'Subway sandwich', '[\"poultry\"]', 1, NULL, NULL, '', 220, NULL, 'web', 'w2', 2);",
    )
    .unwrap();
    drop(conn);
    let s = Service::open(&path).unwrap();
    let foods = s.food_day("2026-12-06").unwrap().entries;
    let of = |name: &str| foods.iter().find(|f| f.name == name).unwrap();
    assert_eq!((of("Mustard").amount, of("Mustard").grams), (None, None));
    assert_eq!(
        (of("Vegetables").grams, &of("Vegetables").product),
        (None, &None)
    );
    // A pack, and a dish that was the whole line, stay.
    assert_eq!(of("Chicken").kcal, Some(110.0));
    assert_eq!(of("Subway sandwich").kcal_about, Some(550.0));
    // Looked up again by its own name, without the line.
    let waits = s.unfound_foods(10).unwrap();
    assert_eq!(waits.len(), 1);
    assert_eq!(
        (waits[0].name.as_str(), waits[0].typed.as_str()),
        ("Vegetables", "")
    );
    std::fs::remove_dir_all(dir).ok();
}

/// The days `from` to `to` without a gym.
fn village(from: &str, to: &str) -> Vec<GymRest> {
    vec![GymRest {
        event: "In Lithuania".into(),
        from: from.parse().unwrap(),
        to: to.parse().unwrap(),
    }]
}

#[test]
fn the_gym_plan_rests_where_there_is_no_gym() {
    let (s, dir) = service();
    s.save_settings(Settings {
        gym_days: vec![5],
        sessions_per_week: 1,
        ..Settings::default()
    })
    .unwrap();
    s.save_exercise(pull_ups("2026-12-11")).unwrap();
    // Friday the 25th, two weeks after the last session.
    let now = at("2026-12-25T16:30:00Z");
    assert!(s.reminder_due(now).unwrap().is_some());
    assert_eq!(s.today("2026-12-25").unwrap().streak_weeks, 0);

    s.set_gym_rest(village("2026-12-14", "2027-01-10"));
    assert_eq!(s.reminder_due(now).unwrap(), None);
    let today = s.today("2026-12-25").unwrap();
    assert_eq!(today.gym_rest.as_deref(), Some("In Lithuania"));
    assert!(!today.planned_today);
    assert_eq!(today.streak_weeks, 1, "a week without a gym breaks nothing");
    let lines = s.habit_lines("2026-12-25").unwrap().join(" ");
    assert!(
        lines.contains("The gym plan rests: no gym during In Lithuania."),
        "{lines}"
    );
    assert!(!lines.contains("since the last gym session"), "{lines}");
    assert!(!lines.contains("planned sessions"), "{lines}");
    let issue = format!("{:?}", s.newsletter("2026-12-27").unwrap());
    assert!(issue.contains("The gym plan rests"), "{issue}");

    // The event moved or its tick went: the plan is back at once.
    s.set_gym_rest(Vec::new());
    assert!(s.reminder_due(now).unwrap().is_some());
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn a_week_partly_without_a_gym_asks_for_its_part() {
    let (s, dir) = service();
    s.set_gym_rest(village("2026-12-17", "2026-12-20"));
    let week = |d: &str| s.sessions_asked(d.parse().unwrap(), 4);
    // Three of the seven days have a gym.
    assert_eq!(week("2026-12-14"), 2);
    assert_eq!(week("2026-12-21"), 4);
    std::fs::remove_dir_all(dir).ok();
}
