use std::cell::RefCell;

use serde_json::Value;

use super::*;

/// A made-up risk (shaped like a real day, with every name replaced) and
/// what the Python code rendered from it: `python_golden.json`.
const GOLDEN: &str = include_str!("python_golden.json");

fn golden() -> (Value, Risk) {
    let golden: Value = serde_json::from_str(GOLDEN).unwrap();
    let risk: Risk = serde_json::from_value(golden["risk"].clone()).unwrap();
    (golden, risk)
}

#[test]
fn digest_content_matches_python() {
    let (golden, risk) = golden();
    assert_eq!(factual_summary(&risk), golden["factual_summary"]);
    assert_eq!(
        forecast_summary(&risk.forecasts, true),
        golden["forecast_summary"]
    );
    let digest = digest_message(&risk.forecasts, false);
    assert_eq!(digest.subject, "Gisel: your spending forecast 🔮");
    assert!(digest.body.starts_with(&format!(
        "{DIGEST_INTRO}\n\nNext 7 days (EUR): habits EUR 368.17"
    )));
    assert!(digest.body.chars().count() <= 1800);
}

struct FakeWriter(std::result::Result<&'static str, ()>);

impl Writer for FakeWriter {
    fn write(&self, _: &Risk) -> std::result::Result<Copy, String> {
        self.0
            .map_err(|()| "down".to_owned())
            .and_then(parse_writer_reply)
    }
}

#[derive(Default)]
struct FakeSender(RefCell<Vec<Message>>);

impl Sender for FakeSender {
    fn send(&self, message: &Message) -> std::result::Result<(), String> {
        self.0.borrow_mut().push(message.clone());
        Ok(())
    }
}

#[test]
fn alert_uses_model_copy_then_every_figure() {
    let (_, risk) = golden();
    let settings = EmailSettings::default();
    let writer = FakeWriter(Ok(
        r#"{"subject":"Gisel: easy does it","body":"Hey, slow down a little. Check your plan first."}"#,
    ));
    let message = compose(
        Plan::Alert {
            severity: Decimal::ONE,
        },
        Some(&risk),
        &risk.forecasts,
        &settings,
        &writer,
        false,
    )
    .unwrap();
    assert_eq!(message.subject, "Gisel: easy does it");
    assert!(message.body.starts_with(
        "Hey, slow down a little. Check your plan first.\n\n2026-10-09–2026-10-11: EUR 274.99"
    ));
    assert!(
        message
            .html_body
            .unwrap()
            .contains("Hey, slow down a little.")
    );

    // A reply with figures (or the model being down) falls back to fixed copy.
    for writer in [
        FakeWriter(Ok(r#"{"subject":"Spent 5","body":"x"}"#)),
        FakeWriter(Err(())),
    ] {
        let m = compose(
            Plan::Alert {
                severity: Decimal::ONE,
            },
            Some(&risk),
            &risk.forecasts,
            &settings,
            &writer,
            false,
        )
        .unwrap();
        assert_eq!(m.subject, Copy::fallback().subject);
    }
    // With the model off, the writer is never asked.
    let off = EmailSettings {
        ai_writer: false,
        ..EmailSettings::default()
    };
    let m = compose(
        Plan::Alert {
            severity: Decimal::ONE,
        },
        Some(&risk),
        &[],
        &off,
        &FakeWriter(Ok(r#"{"subject":"Model","body":"Model."}"#)),
        false,
    )
    .unwrap();
    assert_eq!(m.subject, Copy::fallback().subject);
}

#[test]
fn writer_reply_is_checked_like_python() {
    assert!(parse_writer_reply(r#"{"subject":"Hi","body":"Check your budget."}"#).is_ok());
    assert!(parse_writer_reply(r#"{"subject":"Hi","body":"Spend under 20."}"#).is_err());
    assert!(parse_writer_reply(r#"{"subject":"Hi","body":"ok","extra":1}"#).is_err());
    assert!(parse_writer_reply(r#"{"subject":"","body":"ok"}"#).is_err());
    assert!(parse_writer_reply("not json").is_err());
    let long = vec!["word"; 61].join(" ");
    assert!(parse_writer_reply(&format!(r#"{{"subject":"Hi","body":"{long}"}}"#)).is_err());
    let prompt = writer_prompt(&golden().1);
    assert_eq!(
        prompt,
        r#"{"recent_spending_above_plan":true,"spending_accelerating":true,"unusual_unplanned_spending":false,"budget_group_at_risk":true,"salary_budget_at_risk":true,"next_month_shortfall":true}"#
    );
}

#[test]
fn the_writer_hears_what_an_event_was_about() {
    let risk = Risk {
        events: vec![RiskEvent {
            name: "Parents in \"NL\"".into(),
            note: "My mom visited.".into(),
        }],
        state: vec![this_is_giedrius_types::notify::StateTopic {
            topic: "Overall".into(),
            lines: vec!["Net worth €10.".into()],
        }],
        ..Risk::default()
    };
    let prompt: serde_json::Value = serde_json::from_str(&writer_prompt(&risk)).unwrap();
    assert_eq!(prompt["events"][0]["name"], "Parents in \"NL\"");
    assert_eq!(prompt["events"][0]["note"], "My mom visited.");
    assert_eq!(prompt["state"][0]["lines"][0], "Net worth €10.");
}

fn at(s: &str) -> Timestamp {
    s.parse().unwrap()
}

#[test]
fn plan_sends_once_a_day_and_repeats_on_worsening() {
    let (_, risk) = golden();
    let settings = EmailSettings::default();
    let now = at("2026-10-26T19:30:00Z");
    let receipt = |sent: &str, severity: Option<&str>| Receipt {
        sent_at: at(sent),
        severity: severity.map(|s| s.parse().unwrap()),
    };
    let severity = severity(Some(&risk));
    assert_eq!(
        plan(Some(&risk), true, &settings, None, None, now),
        Plan::Alert { severity }
    );
    // Already sent today (Amsterdam): the digest is held back too.
    let today = receipt("2026-10-26T06:00:00Z", Some("1"));
    assert_eq!(
        plan(Some(&risk), true, &settings, Some(&today), None, now),
        Plan::Quiet
    );
    // Yesterday, much milder: send again.
    let mild = receipt("2026-10-25T19:00:00Z", Some("10"));
    assert!(matches!(
        plan(Some(&risk), true, &settings, Some(&mild), None, now),
        Plan::Alert { .. }
    ));
    // Yesterday, just as bad: the digest instead.
    let same = receipt("2026-10-25T19:00:00Z", Some(&severity.to_string()));
    assert_eq!(
        plan(Some(&risk), true, &settings, Some(&same), None, now),
        Plan::Digest
    );
    // A week later: again.
    let week = receipt("2026-10-19T19:30:00Z", Some(&severity.to_string()));
    assert!(matches!(
        plan(Some(&risk), true, &settings, Some(&week), None, now),
        Plan::Alert { .. }
    ));
    // A good day: the digest once a day, only with forecasts, only when on.
    assert_eq!(plan(None, true, &settings, None, None, now), Plan::Digest);
    assert_eq!(plan(None, false, &settings, None, None, now), Plan::Quiet);
    let digest_today = receipt("2026-10-25T23:30:00Z", None);
    assert_eq!(
        plan(None, true, &settings, None, Some(&digest_today), now),
        Plan::Quiet
    );
    let off = EmailSettings {
        daily_digest: false,
        ..EmailSettings::default()
    };
    assert_eq!(plan(None, true, &off, None, None, now), Plan::Quiet);
}

#[test]
fn schedule_is_due_once_per_local_slot() {
    let zone = TimeZone::get("Europe/Amsterdam").unwrap();
    // 20:00 in Amsterdam is 19:00 UTC in winter time.
    assert_eq!(
        latest_due(at("2026-10-26T19:00:00Z"), &zone, 20),
        at("2026-10-26T19:00:00Z")
    );
    assert_eq!(
        latest_due(at("2026-10-26T18:59:59Z"), &zone, 20),
        at("2026-10-25T19:00:00Z")
    );
    // The DST change: Saturday's slot was 18:00 UTC.
    assert_eq!(
        latest_due(at("2026-10-25T10:00:00Z"), &zone, 20),
        at("2026-10-24T18:00:00Z")
    );

    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(include_str!("../../../storage/src/notify.sql"))
        .unwrap();
    let due = at("2026-10-26T19:00:00Z");
    assert!(!claim(&conn, JOB, at("2026-10-26T18:00:00Z"), due).unwrap());
    assert!(claim(&conn, JOB, at("2026-10-26T19:05:00Z"), due).unwrap());
    // A run in progress (or one that failed) holds the slot for 15 minutes.
    assert!(!claim(&conn, JOB, at("2026-10-26T19:10:00Z"), due).unwrap());
    assert!(claim(&conn, JOB, at("2026-10-26T19:20:00Z"), due).unwrap());
    complete(&conn, JOB, at("2026-10-26T19:21:00Z")).unwrap();
    // Done for today, also after a restart; tomorrow's slot is new.
    assert!(!claim(&conn, JOB, at("2026-10-26T22:00:00Z"), due).unwrap());
    let tomorrow = latest_due(at("2026-10-27T19:30:00Z"), &zone, 20);
    assert!(claim(&conn, JOB, at("2026-10-27T19:30:00Z"), tomorrow).unwrap());
    // The row Python wrote stays readable.
    let stored: String = conn
        .query_row("SELECT lease_until FROM evaluation_schedule", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(stored, "2026-10-27T19:45:00+00:00");
}

#[test]
fn receipts_round_trip() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(include_str!("../../../storage/src/notify.sql"))
        .unwrap();
    assert_eq!(receipt(&conn, ReceiptKind::Alert).unwrap(), None);
    save_receipt(
        &conn,
        ReceiptKind::Alert,
        at("2026-10-26T19:00:00.5Z"),
        Some("12.30".parse().unwrap()),
    )
    .unwrap();
    let r = receipt(&conn, ReceiptKind::Alert).unwrap().unwrap();
    assert_eq!(r.sent_at, at("2026-10-26T19:00:00.5Z"));
    assert_eq!(r.severity.map(decimal_str).as_deref(), Some("12.30"));
    assert!(sent_today(Some(&r), at("2026-10-26T22:59:00Z")));
    assert!(!sent_today(Some(&r), at("2026-10-26T23:00:00Z")));
}

#[test]
fn settings_are_checked_like_the_environment() {
    let mut s = EmailSettings::default();
    assert_eq!(validate(s.clone()).unwrap(), s);
    s.enabled = true;
    assert!(validate(s.clone()).is_err());
    s.recipient = " me@example.com ".into();
    s.username = "me@example.com".into();
    let ok = validate(s.clone()).unwrap();
    assert_eq!(ok.recipient, "me@example.com");
    assert_eq!(Smtp::from_settings(&ok).from, "me@example.com");
    s.sender = "not an address".into();
    assert!(validate(s.clone()).is_err());
    s.sender = String::new();
    s.hour = 24;
    assert!(validate(s).is_err());
    // Alert emails alone need a complete mail setup too.
    let alerts_only = EmailSettings {
        alerts: true,
        ..EmailSettings::default()
    };
    assert!(validate(alerts_only).is_err());
    assert!(!is_email("a@b"));
    assert!(!is_email("a b@c.d"));
    assert!(is_email("a@b.c"));
}

/// A database file with the write tests' tiny ledger, for the service.
fn service(name: &str) -> (Service, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("finance-email-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("finance.sqlite3");
    let store = this_is_giedrius_storage::Store::open(&path).unwrap();
    store
        .connection()
        .execute_batch(include_str!("../writes/test_fixture.sql"))
        .unwrap();
    drop(store);
    (Service::new(path), dir)
}

#[test]
fn runner_keeps_its_slot_and_never_sends_when_off() {
    let (service, dir) = service("runner");
    let sender = FakeSender::default();
    let writer = daily::NoWriter;
    let news = |_: &str| EmailNews::default();
    let now = at("2026-10-26T19:30:00Z");
    // Off by default: nothing happens, nothing is claimed.
    assert_eq!(
        service
            .run_spending_email(now, &writer, &sender, &news)
            .unwrap(),
        RunOutcome::NotDue
    );
    service
        .save_email_settings(EmailSettings {
            enabled: true,
            recipient: "me@example.com".into(),
            username: "me@example.com".into(),
            ..EmailSettings::default()
        })
        .unwrap();
    // Before today's slot (20:00 Amsterdam = 19:00 UTC) yesterday's missed
    // slot is caught up. The fixture ledger was never refreshed recently,
    // so the run is skipped like Python's, and the slot counts as done.
    assert_eq!(
        service
            .run_spending_email(at("2026-10-26T18:30:00Z"), &writer, &sender, &news)
            .unwrap(),
        RunOutcome::Stale
    );
    assert_eq!(
        service
            .run_spending_email(at("2026-10-26T18:45:00Z"), &writer, &sender, &news)
            .unwrap(),
        RunOutcome::NotDue
    );
    assert_eq!(
        service
            .run_spending_email(now, &writer, &sender, &news)
            .unwrap(),
        RunOutcome::Stale
    );
    // Also for a restarted app.
    let again = Service::new(dir.join("finance.sqlite3"));
    assert_eq!(
        again
            .run_spending_email(at("2026-10-26T21:00:00Z"), &writer, &sender, &news)
            .unwrap(),
        RunOutcome::NotDue
    );
    assert!(sender.0.borrow().is_empty());
    let status = again.email_status(false).unwrap();
    assert_eq!(
        status.last_run.as_deref(),
        Some("2026-10-26T19:30:00+00:00")
    );
    assert!(status.settings.enabled);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn rafael_signs_when_he_is_the_persona() {
    let message = Message {
        subject: "Gisel: your spending forecast".into(),
        body: "— Gisel".into(),
        html_body: Some("<td>GISEL</td> The Gisel Report".into()),
        images: Vec::new(),
        dark: false,
    };
    let same = personalise(message.clone(), "Gisel");
    assert_eq!(same, message);
    let his = personalise(message, "Rafael");
    assert_eq!(his.subject, "Rafael: your spending forecast");
    assert_eq!(his.body, "— Rafael");
    assert_eq!(his.html_body.unwrap(), "<td>RAFAEL</td> The Rafael Report");
    assert!(writer_system("Rafael").starts_with("You are Rafael, "));
}

// The daily email ----------------------------------------------------------------

use this_is_giedrius_types::notify::{
    BriefSettings, ChartKind, ChartSeries, EmailBlock, EmailChart, StateTopic,
};

fn chart(id: &str, kind: ChartKind) -> EmailChart {
    EmailChart {
        id: id.into(),
        title: format!("Chart {id}"),
        about: "What it shows".into(),
        kind,
        labels: vec!["Mon".into(), "Tue".into(), "Wed".into()],
        series: vec![ChartSeries {
            name: "Spent".into(),
            values: vec![Some(10.0), Some(40.0), None],
            ..ChartSeries::default()
        }],
        notes: vec!["€10 of €50".into(), "€40 of €50".into(), String::new()],
        prefix: "€".into(),
        ..EmailChart::default()
    }
}

fn content() -> daily::Content {
    let mut facts = this_is_giedrius_types::notify::BriefFacts {
        date: "2026-12-14".into(),
        weekday: "Monday".into(),
        spent_yesterday: vec!["€34".into()],
        ..Default::default()
    };
    facts.state.money = vec![StateTopic {
        topic: "This month".into(),
        lines: vec!["Spent €412 of €900 planned.".into()],
    }];
    facts.state.learn = vec![StateTopic {
        topic: "Learning".into(),
        lines: vec!["Lessons done: 12 of 80 in the whole curriculum.".into()],
    }];
    daily::Content {
        facts,
        warning: Vec::new(),
        charts: vec![
            chart("money_month", ChartKind::Line),
            chart("money_groups", ChartKind::Rows),
            chart("learn_days", ChartKind::Bars),
        ],
    }
}

#[test]
fn a_layout_is_taken_as_the_persona_made_it() {
    let content = content();
    let reply = r#"{"subject":"Venga, €412 down","headline":"Monday, hombre.","tagline":"Not bad.",
        "blocks":[
          {"type":"heading","text":"Money","kicker":"first"},
          {"type":"stats","items":[{"label":"Spent","value":"€412"},{"label":"Yesterday","value":"€34"}]},
          {"type":"chart","id":"money_month"},
          {"type":"chart","id":"money_month"},
          {"type":"chart","id":"made_up"},
          {"type":"sparkles","text":"?"},
          {"type":"callout","text":"12 of 80 lessons.","tone":"good"},
          {"type":"divider"},
          {"type":"list","items":["One thing", ""]}
        ]}"#;
    let layout = daily::parse_layout(reply, &content).unwrap();
    assert_eq!(layout.headline, "Monday, hombre.");
    // A chart shown twice, one not on offer and a block the app does not
    // know are left out; the rest stands in its order.
    assert_eq!(layout.blocks.len(), 6);
    assert_eq!(
        layout.blocks[2],
        EmailBlock::Chart {
            id: "money_month".into()
        }
    );
    assert_eq!(
        layout.blocks[5],
        EmailBlock::List {
            items: vec!["One thing".into()]
        }
    );
}

#[test]
fn a_layout_with_a_made_up_number_or_a_link_is_refused() {
    let content = content();
    let with = |text: &str| {
        format!(
            r#"{{"subject":"Hola","headline":"Hola","blocks":[
            {{"type":"text","text":"{text}"}},{{"type":"text","text":"b"}},{{"type":"text","text":"c"}}]}}"#
        )
    };
    assert!(daily::parse_layout(&with("You spent €412."), &content).is_ok());
    assert!(daily::parse_layout(&with("You spent €413."), &content).is_err());
    assert!(daily::parse_layout(&with("See https://example.com"), &content).is_err());
    assert!(daily::parse_layout("not json", &content).is_err());
    // Too little to be an email.
    assert!(
        daily::parse_layout(
            r#"{"subject":"Hola","headline":"Hola","blocks":[{"type":"divider"}]}"#,
            &content
        )
        .is_err()
    );
}

#[test]
fn the_fixed_layout_shows_everything_and_draws() {
    let mut content = content();
    content.warning = vec!["Unplanned spending: EUR 120.".into()];
    let settings = BriefSettings::default();
    let (layout, source) = daily::compose(&content, &settings, &daily::NoWriter);
    assert_eq!(source, "fixed");
    let shown: Vec<&str> = layout
        .blocks
        .iter()
        .filter_map(|b| match b {
            EmailBlock::Chart { id } => Some(id.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(shown, ["money_month", "money_groups", "learn_days"]);
    assert!(matches!(layout.blocks[0], EmailBlock::Callout { .. }));
    let message = daily::message(&layout, &content, &settings, true, true);
    // Charts over time travel as pictures; the rows chart is table cells.
    let pictures: Vec<&str> = message.images.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(pictures, ["money_month", "learn_days"]);
    let html = message.html_body.unwrap();
    assert!(html.contains("cid:money_month@daily-email"));
    assert!(!html.contains("cid:money_groups"));
    assert!(html.contains("€10 of €50"));
    assert!(html.contains("Test · Monday 14 December"));
    assert!(html.contains("Lessons done: 12 of 80"));
    assert!(message.body.contains("- Mon: €10 of €50"));
    assert!(message.body.contains("[Chart: Chart money_month]"));
}

#[test]
fn the_prompt_offers_charts_without_their_figures() {
    let sent = daily::prompt(&content());
    assert!(sent.contains(r#""id":"money_month""#));
    assert!(sent.contains("What it shows"));
    assert!(!sent.contains("40.0"));
    let system = daily::system_prompt(&BriefSettings::default(), &content());
    assert!(
        !system.contains("{owner}") && !system.contains("{tone}") && !system.contains("{name}")
    );
}

#[test]
fn a_chart_uses_the_apps_axis_and_colours() {
    use this_is_giedrius_types::notify::{ChartColor, Palette, nice_axis};
    let mut c = chart("x", ChartKind::Bars);
    assert_eq!(c.axis(), (0.0, 40.0, vec![0.0, 10.0, 20.0, 30.0, 40.0]));
    assert_eq!(c.print(1234.4), "€1,234");
    // The same round ticks the app's charts print.
    assert_eq!(
        nice_axis(0.0, 2300.0).2,
        [0.0, 600.0, 1200.0, 1800.0, 2400.0]
    );
    assert_eq!(nice_axis(0.0, 236.96).2, [0.0, 60.0, 120.0, 180.0, 240.0]);
    assert_eq!(nice_axis(0.0, 9.0).2, [0.0, 3.0, 6.0, 9.0, 12.0]);
    assert_eq!(nice_axis(-10.0, 30.0).2, [-10.0, 0.0, 10.0, 20.0, 30.0]);
    // A stacked bar reaches the sum of its pieces.
    c.stacked = true;
    c.series.push(c.series[0].clone());
    assert_eq!(c.extent(), (0.0, 80.0));
    // A series is drawn in the app's token for the look in use.
    assert_eq!(ChartColor::One.rgb(&Palette::LIGHT), (0x62, 0x88, 0xcf));
    assert_eq!(ChartColor::One.rgb(&Palette::DARK), (0x69, 0x93, 0xe0));
}

#[test]
fn a_chart_is_laid_out_like_the_apps() {
    use this_is_giedrius_types::notify::{EmailLayout, Palette};
    let layout = EmailLayout {
        blocks: vec![EmailBlock::Chart { id: "x".into() }],
        ..EmailLayout::default()
    };
    let mut c = chart("x", ChartKind::Line);
    c.series.push(c.series[0].clone());
    c.series[1].name = "Planned".into();
    let html = page::render(&layout, &[c], "Rafael", "Monday", false, &Palette::DARK);
    // The axis figures beside the picture, top first, and the labels under.
    let at = |text: &str| html.find(text).unwrap_or_else(|| panic!("no {text}"));
    assert!(at(">€40<") < at(">€20<") && at(">€20<") < at(">€0<"));
    assert!(at("cid:x@daily-email") < at(">Mon<") && at(">Mon<") < at(">Wed<"));
    // The legend names both series, and the page is in the dark look.
    assert!(html.contains("Planned") && html.contains("background:#6993e0"));
    assert!(html.contains("background:#1e1f1c"));
    let light = page::render(&layout, &[], "Rafael", "Monday", false, &Palette::LIGHT);
    assert!(light.contains("background:#f4f3ef"));
}

#[test]
fn a_test_email_is_made_from_the_ledger() {
    let (service, dir) = service("daily-test");
    let settings = EmailSettings::default();
    let news = |_: &str| EmailNews {
        learn: vec![StateTopic {
            topic: "Learning".into(),
            lines: vec!["Streak: 3 days in a row with something done.".into()],
        }],
        charts: vec![chart("learn_days", ChartKind::Bars)],
        ..EmailNews::default()
    };
    let message = service
        .spending_email_test(
            at("2026-10-26T19:30:00Z"),
            &settings,
            &daily::NoWriter,
            &news,
        )
        .unwrap();
    assert!(message.subject.contains("your day"));
    assert!(message.images.iter().any(|c| c.id == "learn_days"));
    assert!(message.html_body.unwrap().contains("Your day in full."));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_forecast_from_home_is_no_warning_while_away() {
    let db = crate::writes::fixture::db();
    let snap = db.snap();
    let now = crate::writes::fixture::now();
    let ctx = Ctx::new(&snap, &now);
    let (_, golden) = golden();
    let mut risk = Risk {
        groups: vec![AtRiskGroup {
            group: "Groceries".into(),
            currency: Currency::eur(),
            spent: Decimal::ZERO,
            expected: Decimal::from(390),
            upper: Decimal::from(450),
            limit: Decimal::from(200),
            daily_room: Decimal::from(8),
        }],
        forecasts: golden.forecasts.clone(),
        ..Risk::default()
    };
    let mut spent = risk.clone();
    assert!(!away_risk(&mut risk, &ctx), "nothing is spent yet");
    // Money that is really gone is still a warning, without the forecast.
    spent.groups[0].spent = Decimal::from(210);
    assert!(away_risk(&mut spent, &ctx));
    assert_eq!(spent.groups.len(), 1);
    assert!(spent.forecasts.is_empty());
}
