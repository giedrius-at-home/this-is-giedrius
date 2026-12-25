use std::collections::HashMap;

use jiff::Zoned;
use rust_decimal::Decimal;
use this_is_giedrius_types::notify::Persona;
use this_is_giedrius_types::report::{Currency, UnitMoney};

use super::*;
use crate::closure::tests::{account, snapshot};
use crate::model::Tx;
use crate::trends::tests::{mapping, out};

fn dec(s: &str) -> Decimal {
    s.parse().unwrap()
}

fn weeks(values: &[&str]) -> Vec<Decimal> {
    values.iter().map(|v| dec(v)).collect()
}

/// Wednesday 25 November, 08:00: six days left in the month.
fn now() -> Zoned {
    "2026-11-25T08:00:00+01:00[Europe/Amsterdam]"
        .parse()
        .unwrap()
}

fn at(day: &str) -> String {
    format!("{day}T12:00:00+01:00[Europe/Amsterdam]")
}

/// Coffee every week: 40 a week for four weeks, then 20 in the last seven
/// days (and 20 the week before: two weeks lower in a row). Groceries
/// steady at 60.
fn snap() -> Snapshot {
    let mut txs: Vec<Tx> = Vec::new();
    // The last seven days are 18–24 November; the weeks before step back by 7.
    let coffee = [
        ("2026-11-24", "20"),
        ("2026-11-17", "25"),
        ("2026-11-10", "40"),
        ("2026-11-03", "40"),
        ("2026-10-27", "40"),
    ];
    for (i, (day, amount)) in coffee.iter().enumerate() {
        txs.push(out(&format!("c{i}"), amount, Some("Coffee"), &at(day)));
        txs.push(out(&format!("g{i}"), "60", Some("Jumbo"), &at(day)));
    }
    // Today's purchase is not part of any week yet.
    txs.push(out("today", "9", Some("Coffee"), &at("2026-11-25")));
    let mut snap = snapshot(vec![account("firefly:1")], txs, &[]);
    snap.group_mappings = vec![mapping("Coffee", "Coffee"), mapping("Jumbo", "Groceries")];
    snap
}

fn group(name: &str, limit: &str, spent: &str) -> GroupAllocation {
    GroupAllocation {
        group: name.into(),
        limit: dec(limit),
        spent: dec(spent),
        remaining: dec(limit) - dec(spent),
        projected_month_end: Decimal::ZERO,
    }
}

fn limits() -> Vec<(Currency, Vec<GroupAllocation>)> {
    vec![(
        Currency::eur(),
        vec![
            group("Coffee", "100", "90"),
            group("Groceries", "300", "150"),
            group("Going out", "50", "60"),
        ],
    )]
}

fn bill(name: &str, due: &str, paid: Option<&str>) -> ScheduledBillPayment {
    ScheduledBillPayment {
        bill_id: name.into(),
        name: name.into(),
        due_on: due.into(),
        paid_on: paid.map(str::to_owned),
        amount: UnitMoney {
            amount: dec("950"),
            currency: Currency::eur(),
        },
        candidate_ids: Vec::new(),
    }
}

fn today_facts() -> BriefFacts {
    facts(
        &limits(),
        &[
            bill("Rent", "2026-11-27", None),
            bill("Gym", "2026-11-24", Some("2026-11-24")),
            bill("Insurance", "2026-12-10", None),
        ],
        &snap(),
        &now(),
        &HashMap::new(),
        &[],
    )
}

#[test]
fn money_is_said_in_whole_units() {
    assert_eq!(say_money(dec("412.49"), &Currency::eur()), "€412");
    assert_eq!(say_money(dec("1250"), &Currency::eur()), "€1,250");
    let sek = Currency {
        code: "SEK".into(),
        minor_unit: 2,
    };
    assert_eq!(say_money(dec("12500.6"), &sek), "12,501 SEK");
}

#[test]
fn a_habit_going_down_two_weeks_in_a_row() {
    let h = habit(
        "Coffee",
        &weeks(&["20", "25", "40", "40", "40"]),
        &Currency::eur(),
    )
    .unwrap();
    assert_eq!(h.direction, "down");
    assert_eq!(h.last_week, "€20");
    assert_eq!(h.usual_week, "€36");
    assert_eq!(h.change_percent, -45);
    assert_eq!(h.weeks_in_a_row, 2);
}

#[test]
fn a_habit_that_is_not_changing() {
    let h = habit(
        "Eating out",
        &weeks(&["62", "58", "60", "61", "59"]),
        &Currency::eur(),
    )
    .unwrap();
    assert_eq!(h.direction, "steady");
    assert_eq!(h.weeks_in_a_row, 5);
    let up = habit(
        "Shopping",
        &weeks(&["120", "90", "60", "60", "60"]),
        &Currency::eur(),
    )
    .unwrap();
    assert_eq!(up.direction, "up");
    assert_eq!(up.weeks_in_a_row, 2);
    assert!(habit("Tiny", &weeks(&["2", "3", "1", "0", "2"]), &Currency::eur()).is_none());
}

#[test]
fn facts_name_what_is_left_the_limits_bills_and_habits() {
    let f = today_facts();
    assert_eq!(f.date, "2026-11-25");
    assert_eq!(f.weekday, "Wednesday");
    // 10 + 150 + 0 left over six days.
    assert_eq!(f.left[0].left, "€160");
    assert_eq!(f.left[0].per_day, "€27");
    assert_eq!(f.left[0].days_left, 6);
    assert_eq!(f.over_limit[0].group, "Going out");
    assert_eq!(f.near_limit[0].group, "Coffee");
    assert_eq!(f.near_limit[0].used_percent, 90);
    // Only the unpaid bill within a week.
    assert_eq!(f.bills_soon.len(), 1);
    assert_eq!(f.bills_soon[0].name, "Rent");
    assert_eq!(f.bills_soon[0].due, "Friday");
    assert_eq!(f.spent_yesterday, ["€80"]);
    // Coffee fell; groceries are steady and not named.
    assert_eq!(f.habits.len(), 1);
    assert_eq!(f.habits[0].group, "Coffee");
    assert_eq!(f.habits[0].direction, "down");
    // Coffee is avoidable by default: the whole picture follows it.
    let avoidable = f.avoidable.as_ref().unwrap();
    assert_eq!(avoidable.direction, "down");
    assert_eq!(avoidable.weeks_in_a_row, 2);
}

#[test]
fn the_model_may_only_use_numbers_from_the_facts() {
    let f = today_facts();
    let ok = r#"{"title":"€160 left, €27 a day","script":"Hola, Gisel here. Vale, you have €160 left for the next 6 days, about €27 a day. Ojo, coffee is at 90 percent, and rent of €950 goes out Friday. But hombre, your coffee habit is actually changing: €20 this week against €36 usually, two weeks in a row. Make it at home once more today; nobody needs a new life, just a slightly better Wednesday."}"#;
    let Written { title, script, gif } = parse_brief(ok, &f, BriefLength::Normal).unwrap();
    assert_eq!(title, "€160 left, €27 a day");
    assert!(script.starts_with("Hola, Gisel here."));
    assert_eq!(gif, "", "no gif asked for, none given");
    let with_gif = ok.replacen("{", r#"{"gif":"Money On  Fire","#, 1);
    assert_eq!(
        parse_brief(&with_gif, &f, BriefLength::Normal).unwrap().gif,
        "money on fire"
    );
    // A bad GIF search is dropped, the brief stays.
    let odd_gif = ok.replacen("{", r#"{"gif":"https://x.y/€160","#, 1);
    assert_eq!(
        parse_brief(&odd_gif, &f, BriefLength::Normal).unwrap().gif,
        ""
    );
    let labelled = ok.replace("nobody needs", "life lesson: nobody needs");
    assert!(parse_brief(&labelled, &f, BriefLength::Normal).is_err());
    let invented = ok.replace("€160 left for", "€175 left for");
    assert!(parse_brief(&invented, &f, BriefLength::Normal).is_err());
    assert!(
        parse_brief(
            r#"{"title":"x","script":"too short"}"#,
            &f,
            BriefLength::Normal
        )
        .is_err()
    );
    assert!(parse_brief("not json", &f, BriefLength::Normal).is_err());
}

#[test]
fn the_brief_speaks_to_the_move_habits_when_there_are_any() {
    // Money alone: the facts do not name Move at all.
    let plain = today_facts();
    assert!(
        !serde_json::to_string(&plain)
            .unwrap()
            .contains("move_habits")
    );
    assert!(
        !fixed_brief(&plain, &BriefSettings::default())
            .script
            .contains("off the money")
    );
    let with = BriefFacts {
        move_habits: vec![
            "Gym: 2 of 3 planned sessions this week.".into(),
            "Yesterday's food scored 73 of 100: close.".into(),
        ],
        ..today_facts()
    };
    assert!(
        serde_json::to_string(&with)
            .unwrap()
            .contains("scored 73 of 100")
    );
    // The fixed script says the first line; the writer may say their numbers.
    assert!(
        fixed_brief(&with, &BriefSettings::default())
            .script
            .contains("And off the money: Gym: 2 of 3 planned sessions this week.")
    );
    assert!(allowed_numbers(&with).contains(&"73".to_owned()));
    assert!(!allowed_numbers(&plain).contains(&"73".to_owned()));
    let prompt = system_prompt(&BriefSettings::default(), &with);
    assert!(prompt.contains("move_habits") && !prompt.contains('{'));
}

#[test]
fn the_fixed_script_is_honest_about_habits() {
    let Written {
        title,
        script: tagged,
        gif,
    } = fixed_brief(&today_facts(), &BriefSettings::default());
    assert!(tagged.starts_with("[emotion=warm]Hola, Gisel here."));
    assert_eq!(gif, "disappointed face palm");
    let named = BriefSettings {
        owner_name: "Giedrius".into(),
        ..BriefSettings::default()
    };
    assert!(
        fixed_brief(&today_facts(), &named)
            .script
            .starts_with("[emotion=warm]Hola Giedrius, Gisel here.")
    );
    let script = plain_script(&tagged);
    assert_eq!(title, "€160 left, €27 a day");
    assert!(script.starts_with("Hola, Gisel here. Vale, you have €160 left"));
    assert!(script.contains("Ojo, Going out is over its limit"));
    assert!(script.contains("Rent of €950 goes out Friday."));
    assert!(script.contains("It is changing, bueno."));
    assert!(!script.to_lowercase().contains("lesson"));
    // Every number in the fixed script passes the model's check too.
    let reply = serde_json::json!({ "title": title, "script": tagged }).to_string();
    assert!(parse_brief(&reply, &today_facts(), BriefLength::Normal).is_ok());
}

#[test]
fn delivery_tags_reach_the_voice_and_unknown_ones_are_refused() {
    let f = today_facts();
    let script = "[emotion=warm]Hola, Gisel here. Vale, you have €160 left for the next 6 days, about €27 a day. [sigh] Ojo, coffee is at 90 percent, and rent of €950 goes out Friday. [emotion=playful]But hombre, your coffee habit is actually changing: €20 this week against €36 usually, two weeks in a row. [chuckle] Make it at home once more today; [pace=slow]nobody needs a new life, just a slightly better Wednesday.";
    let reply = |s: &str| serde_json::json!({ "title": "€160 left", "script": s }).to_string();
    let kept = parse_brief(&reply(script), &f, BriefLength::Normal)
        .unwrap()
        .script;
    assert_eq!(kept, script);
    assert_eq!(
        plain_script("[emotion=warm]Hola. [sigh] Ojo , rent [pace=slow]goes out."),
        "Hola. Ojo, rent goes out."
    );
    for bad in [
        "[emotion=furious]",
        "[whispers]",
        "[pace=warp]",
        "[note: 12]",
    ] {
        let s = script.replacen("[sigh]", bad, 1);
        assert!(
            parse_brief(&reply(&s), &f, BriefLength::Normal).is_err(),
            "{bad}"
        );
    }
    for good in ["[pause]", "[pause=long]", "[throat clearing]"] {
        let s = script.replacen("[sigh]", good, 1);
        assert!(
            parse_brief(&reply(&s), &f, BriefLength::Normal).is_ok(),
            "{good}"
        );
    }
    let loose = script.replacen("[sigh]", "sigh]", 1);
    assert!(parse_brief(&reply(&loose), &f, BriefLength::Normal).is_err());
    let many = format!("{}{script}", "[breath] ".repeat(12));
    assert!(parse_brief(&reply(&many), &f, BriefLength::Normal).is_err());
    let prompt = system_prompt(&BriefSettings::default(), &f);
    assert!(prompt.contains("[pause] and [pause=long]") && prompt.contains("voice note"));
    assert!(prompt.contains("wistful") && prompt.contains("[chuckle]") && !prompt.contains('{'));
}

struct Failing;
impl BriefWriter for Failing {
    fn write(&self, _: &BriefFacts, _: &BriefSettings) -> std::result::Result<Written, String> {
        Err("down".into())
    }
}

#[test]
fn a_failing_writer_falls_back_to_the_fixed_script() {
    let rafael = BriefSettings {
        persona: Persona::Rafael,
        ..BriefSettings::default()
    };
    let (written, source) = compose(&today_facts(), &rafael, &Failing);
    assert_eq!(source, "fixed");
    assert!(plain_script(&written.script).starts_with("Hola, Rafael here."));
}

#[test]
fn briefs_are_saved_with_audio_and_pruned() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(include_str!("../../storage/src/brief.sql"))
        .unwrap();
    conn.execute_batch(include_str!("../../storage/src/brief_gif.sql"))
        .unwrap();
    assert_eq!(load_settings(&conn).unwrap(), BriefSettings::default());
    let brief = |date: &str| Brief {
        date: date.into(),
        created_at: "2026-11-25T07:00:00Z".into(),
        title: "t".into(),
        script: "s".into(),
        source: "fixed".into(),
        has_audio: true,
        facts: BriefFacts::default(),
        voice_id: "voice_483".into(),
        persona: "Rafael".into(),
        gif: "slow clap".into(),
    };
    save(&conn, &brief("2026-11-01"), None).unwrap();
    save(&conn, &brief("2026-11-25"), Some(b"ID3")).unwrap();
    let latest = latest(&conn).unwrap().unwrap();
    assert_eq!(latest.date, "2026-11-25");
    assert!(latest.has_audio);
    assert_eq!(latest.voice_id, "voice_483");
    assert_eq!(latest.persona, "Rafael");
    assert_eq!(latest.gif, "slow clap");
    assert_eq!(audio(&conn, "2026-11-25").unwrap().unwrap(), b"ID3");
    // More than two weeks old: gone.
    assert!(audio(&conn, "2026-11-01").unwrap().is_none());
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM voice_briefs", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 1);
    // The writer is shown what a model said before, without its tags.
    let mut said = brief("2026-11-24");
    said.source = "mistral".into();
    said.script = "[emotion=warm]Hola. [sigh] Vale.".into();
    save(&conn, &said, None).unwrap();
    assert!(recent_scripts(&conn, "2026-11-24").unwrap().is_empty());
    let mut f = today_facts();
    f.recent = recent_scripts(&conn, "2026-11-26").unwrap();
    assert_eq!(f.recent, vec!["Hola. Vale.".to_owned()]);
    let prompt = system_prompt(&BriefSettings::default(), &f);
    assert!(prompt.contains("Do not repeat it") && prompt.contains("- Hola. Vale."));
    assert!(!serde_json::to_string(&f).unwrap().contains("Hola"));
}

#[test]
fn the_prompt_follows_persona_length_and_style() {
    let facts = today_facts();
    let gisel = system_prompt(&BriefSettings::default(), &facts);
    assert!(gisel.starts_with("You are Gisel, from Spain"));
    assert!(gisel.contains("70 to 140 words"));
    assert!(!gisel.contains('{'));
    assert!(gisel.contains("talk to the owner every morning"));
    let rafael = system_prompt(
        &BriefSettings {
            persona: Persona::Rafael,
            length: BriefLength::Short,
            style: "Be drier.".into(),
            owner_name: "Giedrius".into(),
            ..BriefSettings::default()
        },
        &facts,
    );
    assert!(rafael.starts_with("You are Rafael"));
    assert!(rafael.contains("45 to 85 words"));
    assert!(rafael.ends_with("Be drier."));
    assert!(rafael.contains("talk to Giedrius every morning"));
    assert!(rafael.contains("\"gif\"") && !rafael.contains('{'));
    assert!(
        validate(BriefSettings {
            owner_name: "  Giedrius   M. ".into(),
            ..BriefSettings::default()
        })
        .unwrap()
        .owner_name
            == "Giedrius M."
    );
    for bad in ["{name}", "R2D2", &"a".repeat(MAX_OWNER_NAME + 1)] {
        assert!(
            validate(BriefSettings {
                owner_name: bad.into(),
                ..BriefSettings::default()
            })
            .is_err(),
            "{bad}"
        );
    }
    assert!(
        validate(BriefSettings {
            style: "Say 3 jokes".into(),
            ..BriefSettings::default()
        })
        .is_err()
    );
    assert!(
        validate(BriefSettings {
            style: "x".repeat(MAX_STYLE + 1),
            ..BriefSettings::default()
        })
        .is_err()
    );
}

fn voice(id: &str, slug: &str, name: &str) -> VoiceOption {
    VoiceOption {
        id: id.into(),
        slug: slug.into(),
        name: name.into(),
        ..VoiceOption::default()
    }
}

fn paul_and_elena() -> Vec<VoiceOption> {
    vec![
        voice("p-n", "paul_neutral", "Paul - Neutral"),
        voice("p-h", "paul_happy", "Paul - Happy"),
        voice("p-x", "paul_excited", "Paul - Excited"),
        voice("p-f", "paul_frustrated", "Paul - Frustrated"),
        voice("p-c", "paul_confident", "Paul - Confident"),
        voice("o-s", "gb_oliver_sad", "Oliver"),
        voice("o-c", "gb_oliver_cheerful", "Oliver"),
        voice("e", "voice_483", "Elena"),
    ]
}

#[test]
fn the_mood_follows_the_day() {
    let mut f = today_facts();
    // Going out is over its limit: low.
    assert_eq!(moods(&f)[0], "frustrated");
    f.over_limit.clear();
    // Avoidable spending down two weeks: happy.
    assert_eq!(moods(&f)[0], "happy");
    f.avoidable.as_mut().unwrap().weeks_in_a_row = 3;
    assert_eq!(moods(&f)[0], "excited");
    f.avoidable.as_mut().unwrap().direction = "steady".into();
    assert_eq!(moods(&f)[0], "confident");
    assert_eq!(moods(&f).last(), Some(&"neutral"));
}

#[test]
fn a_mood_version_of_the_chosen_voice_speaks_when_there_is_one() {
    let voices = paul_and_elena();
    let mut f = today_facts();
    f.over_limit.clear();
    let paul = BriefSettings {
        voice_id: "p-n".into(),
        ..BriefSettings::default()
    };
    assert_eq!(pick_voice(&paul, &voices, &f), "p-h");
    // Chosen by slug works too.
    let by_slug = BriefSettings {
        voice_id: "paul_neutral".into(),
        ..BriefSettings::default()
    };
    assert_eq!(pick_voice(&by_slug, &voices, &f), "p-h");
    // Over the limit: Paul is frustrated; Oliver (by slug) has no
    // frustrated version, so sad.
    let over = today_facts();
    assert_eq!(pick_voice(&paul, &voices, &over), "p-f");
    let oliver = BriefSettings {
        voice_id: "o-c".into(),
        ..BriefSettings::default()
    };
    assert_eq!(pick_voice(&oliver, &voices, &over), "o-s");
    // Elena has no versions; mood off keeps the pick.
    assert_eq!(
        pick_voice(&BriefSettings::default(), &voices, &f),
        "voice_483"
    );
    assert!(mood_versions("voice_483", &voices).is_empty());
    let off = BriefSettings {
        match_mood: false,
        ..paul
    };
    assert_eq!(pick_voice(&off, &voices, &f), "p-n");
}

#[test]
fn personas_bring_their_own_voice() {
    assert_eq!(BriefSettings::default().chosen_voice(), "voice_483");
    let rafael = BriefSettings {
        persona: Persona::Rafael,
        ..BriefSettings::default()
    };
    assert_eq!(rafael.chosen_voice(), "voice_3143");
    assert_eq!(
        BriefSettings {
            voice_id: "mine".into(),
            ..rafael
        }
        .chosen_voice(),
        "mine"
    );
    // Settings saved before personas still load, as Gisel.
    let old: BriefSettings = serde_json::from_str(r#"{"enabled":true,"hour":7}"#).unwrap();
    assert_eq!(old.persona, Persona::Gisel);
    assert_eq!(old.expressiveness, 20);
    assert!(old.match_mood);
    assert!(
        validate(BriefSettings {
            expressiveness: 40,
            ..BriefSettings::default()
        })
        .is_ok()
    );
    assert!(
        validate(BriefSettings {
            expressiveness: 41,
            ..BriefSettings::default()
        })
        .is_err()
    );
}

#[test]
fn settings_are_checked() {
    assert!(
        validate(BriefSettings {
            hour: 24,
            ..BriefSettings::default()
        })
        .is_err()
    );
    assert!(
        validate(BriefSettings {
            voice_id: "has space".into(),
            ..BriefSettings::default()
        })
        .is_err()
    );
    assert_eq!(
        validate(BriefSettings {
            voice_id: " v1 ".into(),
            ..BriefSettings::default()
        })
        .unwrap()
        .voice_id,
        "v1"
    );
    for (chat, ok) in [
        ("", true),
        (" 123456789 ", true),
        ("-1001234567890", true),
        ("@me", false),
        ("-", false),
    ] {
        let checked = validate(BriefSettings {
            telegram_chat: chat.into(),
            ..BriefSettings::default()
        });
        assert_eq!(checked.is_ok(), ok, "{chat:?}");
    }
}

#[test]
fn each_day_starts_and_ends_its_own_way() {
    let mut facts = today_facts();
    let settings = BriefSettings {
        persona: Persona::Rafael,
        owner_name: "Giedrius".into(),
        ..BriefSettings::default()
    };
    let mut greeted = 0;
    let mut shapes = std::collections::BTreeSet::new();
    for day in 1..=126 {
        let date = jiff::civil::date(2026, 1, 1) + jiff::Span::new().days(day - 1);
        facts.date = date.to_string();
        let prompt = system_prompt(&settings, &facts);
        assert!(!prompt.contains('{'), "{date}: a placeholder is left");
        greeted += usize::from(prompt.contains("\"Hola Giedrius, Rafael here.\""));
        let (opening, closing) = shape(&facts.date);
        shapes.insert((
            opening,
            closing,
            facts.date.parse::<Date>().unwrap().day_of_year() % 2,
        ));
    }
    assert_eq!(greeted, 18, "the full introduction is one day in seven");
    assert_eq!(shapes.len(), 126);
}

#[test]
fn the_days_take_turns_between_loving_and_savage() {
    assert_eq!(Tone::of_day("2026-11-26"), Tone::Savage);
    assert_eq!(Tone::of_day("2026-11-27"), Tone::MeanButLoving);
    let mut facts = today_facts();
    let settings = BriefSettings {
        owner_name: "Giedrius".into(),
        ..BriefSettings::default()
    };
    facts.date = "2026-11-27".into();
    let loving = system_prompt(&settings, &facts);
    facts.date = "2026-11-26".into();
    let savage = system_prompt(&settings, &facts);
    assert!(loving.contains("mean but loving") && !loving.contains("full savage"));
    assert!(savage.contains("full savage") && savage.contains("roast Giedrius hard"));
}

/// A trip from Thursday 19 to Saturday 21 November with a €200 dinner out.
fn with_trip() -> (Snapshot, Vec<EventClaim>) {
    let mut snap = snap();
    let mut txs = snap.transactions.clone();
    txs.push(out("trip", "200", Some("Coffee"), &at("2026-11-20")));
    snap.transactions = txs;
    let mut trip = crate::events::tests::claim("2026-11-19", "2026-11-21");
    trip.currency = Currency::eur();
    (snap, vec![trip])
}

#[test]
fn what_an_event_spent_is_not_a_habit() {
    let (snap, trip) = with_trip();
    let coffee = |events: &[EventClaim]| {
        facts(&limits(), &[], &snap, &now(), &HashMap::new(), events)
            .habits
            .into_iter()
            .find(|h| h.group == "Coffee")
            .unwrap()
    };
    // Counted as everyday spending, the dinner makes coffee explode.
    assert_eq!(coffee(&[]).direction, "up");
    // As the trip's, the week is the four days at home against the same
    // weekdays before: 20 against 36.25, still going down.
    let habit = coffee(&trip);
    assert_eq!(habit.last_week, "€20");
    assert_eq!(habit.direction, "down");
}

#[test]
fn a_week_mostly_away_says_nothing_about_habits() {
    let (snap, mut trip) = with_trip();
    trip[0].ends = "2026-11-24".parse().unwrap();
    let f = facts(&limits(), &[], &snap, &now(), &HashMap::new(), &trip);
    assert!(f.habits.is_empty() && f.avoidable.is_none());
    // Yesterday was the trip's too.
    assert!(f.spent_yesterday.is_empty());
}

#[test]
fn weeks_before_are_compared_on_the_days_at_home() {
    let own = |away: &[usize]| -> Vec<bool> { (0..21).map(|d| !away.contains(&d)).collect() };
    let days: Vec<Decimal> = (0..21).map(|_| dec("10")).collect();
    assert_eq!(
        habit_weeks(&days, &own(&[])),
        Some(weeks(&["70", "70", "70"]))
    );
    // Two days away last week: every week is its other five days.
    assert_eq!(
        habit_weeks(&days, &own(&[3, 4])),
        Some(weeks(&["50", "50", "50"]))
    );
    // A week that was away on a compared day is left out.
    assert_eq!(habit_weeks(&days, &own(&[9])), Some(weeks(&["70", "70"])));
    assert_eq!(habit_weeks(&days, &own(&[0, 1, 2, 3])), None);
}

#[test]
fn an_event_is_told_with_its_note_and_cost_and_handled_gently() {
    let (snap, mut trip) = with_trip();
    trip[0].name = "Parents in [NL]".into();
    trip[0].note = "My mom visited, I paid for nearly everything.".into();
    let with =
        |events: &[EventClaim]| facts(&limits(), &[], &snap, &now(), &HashMap::new(), events);
    let f = with(&trip);
    assert_eq!(
        f.events,
        vec![BriefEvent {
            name: "Parents in NL".into(),
            note: "My mom visited, I paid for nearly everything.".into(),
            when: "ended 4 days ago".into(),
            spent: "€200".into(),
            away: false,
            no_gym: false,
        }]
    );
    let settings = BriefSettings {
        owner_name: "Giedrius".into(),
        ..BriefSettings::default()
    };
    let prompt = system_prompt(&settings, &f);
    assert!(prompt.contains("be lenient about events") && !prompt.contains('{'));
    assert!(
        fixed_brief(&f, &settings)
            .script
            .contains("Parents in NL came to €200")
    );
    // Without events neither the rules nor the key are there.
    let none = with(&[]);
    assert!(!system_prompt(&settings, &none).contains("lenient"));
    assert!(!serde_json::to_string(&none).unwrap().contains("events"));
}

#[test]
fn only_events_on_now_or_just_over_are_told() {
    let claim = crate::events::tests::claim;
    let told = |starts: &str, ends: &str, today: &str| {
        event_facts(&[claim(starts, ends)], &[], today.parse().unwrap())
            .pop()
            .map(|e| e.when)
    };
    let when = |text: &str| Some(text.to_owned());
    assert_eq!(told("2026-11-26", "2026-11-28", "2026-11-25"), None);
    assert_eq!(
        told("2026-11-25", "2026-11-28", "2026-11-25"),
        when("on now, 3 days to go after today")
    );
    assert_eq!(
        told("2026-11-20", "2026-11-25", "2026-11-25"),
        when("on now, last day today")
    );
    // Over early this month still explains it; last month's only for a week.
    assert_eq!(
        told("2026-11-01", "2026-11-03", "2026-11-25"),
        when("ended 22 days ago")
    );
    assert_eq!(
        told("2026-11-20", "2026-11-28", "2026-12-05"),
        when("ended 7 days ago")
    );
    assert_eq!(told("2026-11-20", "2026-11-28", "2026-12-06"), None);
}

#[test]
fn the_state_comes_with_its_rules_and_its_figures_may_be_said() {
    let mut f = today_facts();
    f.state = Default::default();
    let settings = BriefSettings::default();
    assert!(!system_prompt(&settings, &f).contains("whole picture"));
    assert!(!allowed_numbers(&f).contains(&"12,345".to_owned()));
    f.state
        .money
        .push(this_is_giedrius_types::notify::StateTopic {
            topic: "Overall".into(),
            lines: vec!["Net worth €12,345.".into()],
        });
    let prompt = system_prompt(&settings, &f);
    assert!(prompt.contains("whole picture") && !prompt.contains('{'));
    assert!(allowed_numbers(&f).contains(&"12,345".to_owned()));
}

#[test]
fn a_dial_saved_above_the_range_still_loads_and_saves() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE brief_settings (singleton INTEGER PRIMARY KEY, payload_json TEXT);
         INSERT INTO brief_settings VALUES (1, '{\"expressiveness\":45}');",
    )
    .unwrap();
    let loaded = load_settings(&conn).unwrap();
    assert_eq!(loaded.expressiveness, 40);
    assert!(validate(loaded).is_ok());
}

/// In Lithuania since the 19th, ticked away and without a gym, with no
/// budget of its own; the bank was read this morning.
fn in_lithuania() -> (Snapshot, Vec<EventClaim>) {
    let mut snap = snap();
    snap.transactions
        .retain(|t| t.occurred_at.date() < "2026-11-20".parse::<Date>().unwrap());
    snap.sync_health = (Some(now().timestamp()), None, false);
    let mut trip = crate::events::tests::claim("2026-11-19", "2026-12-10");
    trip.name = "In Lithuania".into();
    trip.currency = Currency::eur();
    trip.unpriced = true;
    trip.away = true;
    trip.no_gym = true;
    (snap, vec![trip])
}

#[test]
fn quiet_days_away_are_good_news_and_the_cap_is_a_choice() {
    let (snap, trip) = in_lithuania();
    let low = vec![(Currency::eur(), vec![group("Groceries", "200", "10")])];
    let f = facts(&low, &[], &snap, &now(), &HashMap::new(), &trip);
    // The last purchase was on the 17th: the 18th to the 24th were quiet.
    assert_eq!(f.days_without_spending, 7);
    assert_eq!(f.spent_yesterday, ["€0"]);
    assert_eq!(f.left[0].cap, "€200");
    assert_eq!(f.left[0].pace, "inside the cap");
    assert!(f.events[0].is_on() && f.events[0].away && f.events[0].no_gym);
    let prompt = system_prompt(&BriefSettings::default(), &f);
    for rule in [
        "A low cap is a decision, not a shortage",
        "is away from home right now",
        "the gym plan rests",
    ] {
        assert!(prompt.contains(rule), "{rule}");
    }
    assert!(!prompt.contains('{'));
    assert!(
        fixed_brief(&f, &BriefSettings::default())
            .script
            .contains("7 days in a row without spending anything")
    );
    // Over the cap's pace is still said.
    let fast = vec![(Currency::eur(), vec![group("Groceries", "200", "190")])];
    let f = facts(&fast, &[], &snap, &now(), &HashMap::new(), &trip);
    assert_eq!(f.left[0].pace, "ahead of the cap");
}

#[test]
fn an_old_ledger_claims_no_quiet_days() {
    let (mut snap, trip) = in_lithuania();
    snap.sync_health = (None, None, false);
    let f = facts(&limits(), &[], &snap, &now(), &HashMap::new(), &trip);
    assert_eq!(f.days_without_spending, 0);
    assert!(f.spent_yesterday.is_empty());
}

#[test]
fn the_rules_of_a_trip_end_with_it() {
    let (snap, mut trip) = in_lithuania();
    trip[0].ends = "2026-11-23".parse().unwrap();
    let f = facts(&limits(), &[], &snap, &now(), &HashMap::new(), &trip);
    let prompt = system_prompt(&BriefSettings::default(), &f);
    assert!(prompt.contains("A low cap is a decision"));
    assert!(!prompt.contains("away from home right now") && !prompt.contains("gym plan rests"));
}

#[test]
fn a_usual_day_is_told_apart_at_home_and_away() {
    let (snap, trip) = with_trip();
    let mut trip = trip;
    trip[0].away = true;
    let days = |events: &[EventClaim]| {
        facts(&limits(), &[], &snap, &now(), &HashMap::new(), events)
            .state
            .money
            .pop()
            .unwrap()
            .lines
    };
    // €200 in one payment is no usual day, so the trip's days are at €0.
    let lines = days(&trip);
    assert_eq!(lines.len(), 2, "{lines:?}");
    // €465 over 27 October to 24 November less the three days away.
    assert!(
        lines[0].starts_with("At home: about €18 a day on everyday things, mostly Groceries"),
        "{lines:?}"
    );
    assert_eq!(
        lines[1],
        "Away from home: about €0 a day on everyday things (over 3 days)."
    );
    // An event that is not ticked is neither.
    trip[0].away = false;
    assert_eq!(days(&trip).len(), 1);
}

#[test]
fn what_the_owner_wrote_about_themselves_is_checked() {
    let about = |text: &str| {
        validate(BriefSettings {
            about: text.into(),
            ..BriefSettings::default()
        })
    };
    assert_eq!(
        about(" €200 is my choice. ").unwrap().about,
        "€200 is my choice."
    );
    assert!(about(&"x".repeat(MAX_ABOUT + 1)).is_err());
}
