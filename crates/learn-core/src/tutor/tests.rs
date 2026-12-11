use std::cell::RefCell;
use std::collections::VecDeque;

use learn_types::tutor::{Evidence, Move, ToolState};
use serde_json::json;

use super::tools::NotHere;
use super::*;

/// A model that answers from a script and keeps what it was told.
struct Scripted {
    answers: RefCell<VecDeque<String>>,
    told: RefCell<Vec<(String, String)>>,
}

impl Scripted {
    fn new(answers: &[Value]) -> Self {
        Self {
            answers: RefCell::new(answers.iter().map(Value::to_string).collect()),
            told: RefCell::new(Vec::new()),
        }
    }

    fn says(text: &str) -> Self {
        Self::new(&[json!({ "say": text })])
    }

    fn calls(&self) -> usize {
        self.told.borrow().len()
    }

    fn system(&self, call: usize) -> String {
        self.told.borrow()[call].0.clone()
    }

    fn prompt(&self, call: usize) -> String {
        self.told.borrow()[call].1.clone()
    }
}

impl Model for Scripted {
    fn name(&self) -> String {
        "scripted".to_owned()
    }

    fn ask(&self, system: &str, prompt: &str) -> Result<String, String> {
        self.told
            .borrow_mut()
            .push((system.to_owned(), prompt.to_owned()));
        self.answers
            .borrow_mut()
            .pop_front()
            .ok_or_else(|| "The script ran out.".to_owned())
    }
}

/// A laptop's tools, as the desktop app will give them: everything runs.
struct Laptop {
    passes: bool,
}

impl Tools for Laptop {
    fn state(&self, tool: Tool) -> ToolState {
        ToolState {
            tool,
            available: true,
            why: String::new(),
        }
    }

    fn run(&self, tool: Tool, _spot: &Spot, asked: &str) -> ToolRun {
        ToolRun {
            tool,
            asked: asked.to_owned(),
            ran: true,
            passed: self.passes,
            output: if self.passes {
                "test result: ok. 4 passed".to_owned()
            } else {
                "test result: FAILED. 3 passed; 1 failed".to_owned()
            },
        }
    }
}

const TODAY: &str = "2026-12-09";

fn service() -> (Service, std::path::PathBuf) {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("learn-tutor-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let service = Service::open(&dir.join("learn.sqlite3")).expect("opens");
    (service, dir)
}

/// The step of `bits.binary` that asks the question `three`.
fn question_spot() -> Spot {
    let lesson = learn_content::lesson("bits.binary").expect("lesson");
    let step = lesson
        .steps
        .iter()
        .position(|s| matches!(s, Step::Question(q) if q.id == "bits.binary.three"))
        .expect("question");
    Spot::Lesson {
        lesson: "bits.binary".into(),
        step: count(step),
    }
}

/// [`question_spot`], with the owner's progress having reached it.
fn at_question(s: &Service) -> Spot {
    let spot = question_spot();
    let Spot::Lesson { step, .. } = &spot else {
        unreachable!()
    };
    s.reach("bits.binary", *step, TODAY).expect("reached");
    spot
}

fn build_spot() -> Spot {
    Spot::Build {
        build: "riscv".into(),
        milestone: "m7_cache".into(),
    }
}

fn ask(spot: &Spot, mode: Mode, text: &str, prediction: &str) -> Ask {
    Ask {
        spot: spot.clone(),
        mode,
        text: text.to_owned(),
        prediction: prediction.to_owned(),
    }
}

#[test]
fn each_hint_is_one_rung_up_and_the_last_feeds_review() {
    let (s, dir) = service();
    let spot = at_question(&s);
    let mut rungs = Vec::new();
    for at in 0..4 {
        let model = Scripted::says("What have you tried so far?");
        let reply = s
            .ask_tutor(&ask(&spot, Mode::Hint, "", ""), TODAY, &model, &NotHere)
            .expect("a hint");
        let rung = reply.rung.expect("a rung");
        assert!(
            model
                .system(0)
                .contains(&format!("rung {} of 4", rung.number()))
        );
        // The answer is kept from the model on the first two rungs.
        assert_eq!(
            model.prompt(0).contains("Its right answer"),
            rung >= Rung::Narrower
        );
        assert_eq!(reply.model, "scripted");
        assert!(reply.ran_nothing && !reply.withheld);
        match at {
            // The pointer's place in the lesson is chosen in code.
            1 => {
                assert_eq!(reply.sources.len(), 1);
                assert_eq!(reply.sources[0].lesson, "bits.binary");
                let Spot::Lesson { step, .. } = &spot else {
                    unreachable!()
                };
                assert!(reply.sources[0].step.is_some_and(|at| at < *step));
            }
            // The last rung, reached for the first time: a mistake.
            3 => {
                assert_eq!(reply.requeued, ["bits.binary.three"]);
                assert_eq!(reply.wants, Wants::ExplainBack);
                assert!(!reply.more_hints);
            }
            _ => assert!(reply.requeued.is_empty() && reply.more_hints),
        }
        rungs.push(rung.number());
    }
    assert_eq!(rungs, [1, 2, 3, 4]);
    // Asked again at the top: refused in code, and the model is not asked.
    let model = Scripted::says("Next line: `let rd = (word >> 7) & 0x1f;`");
    let again = s.ask_tutor(&ask(&spot, Mode::Hint, "", ""), TODAY, &model, &NotHere);
    assert_eq!(again, Err(LADDER_DONE.to_owned()));
    assert_eq!(model.calls(), 0);
    // The question is back in Review tomorrow, and the mistake is a gap's evidence.
    assert!(s.reviews(TODAY).expect("reviews").is_empty());
    let due = s.reviews("2026-12-10").expect("reviews");
    assert_eq!(due.len(), 1);
    assert_eq!(due[0].question.id, "bits.binary.three");
    let gaps = s.gaps(TODAY).expect("gaps");
    assert_eq!(gaps.len(), 1);
    assert!(matches!(
        &gaps[0].evidence[0],
        Evidence::Step { lesson, what, .. } if lesson == "bits.binary" && what.contains("every rung")
    ));
    // The panel shows what was said, and where the ladder stands.
    let panel = s.tutor_panel(&spot, &NotHere).expect("panel");
    assert_eq!(panel.rung, Some(Rung::Name));
    assert_eq!(panel.log.len(), 4);
    assert_eq!(panel.modes, Mode::ALL);
    s.tutor_reset(&spot).expect("reset");
    let panel = s.tutor_panel(&spot, &NotHere).expect("panel");
    assert!(panel.rung.is_none() && panel.log.is_empty());
    // Where nothing runs there is no builds folder, not even in the JSON.
    assert_eq!(panel.builds_folder, None);
    let json = serde_json::to_value(&panel).expect("json");
    assert!(json.get("builds_folder").is_none());
    // The laptop's folder is kept apart from the options.
    assert_eq!(s.builds_folder().expect("folder"), "");
    s.save_builds_folder("/Users/me/code").expect("saved");
    assert_eq!(s.builds_folder().expect("folder"), "/Users/me/code");
    assert_eq!(s.tutor_options().expect("options"), panel.options);
    assert_eq!(
        s.tutor_panel(&spot, &Laptop { passes: true })
            .expect("panel")
            .builds_folder,
        None
    );
    s.save_builds_folder("").expect("unset");
    assert_eq!(s.builds_folder().expect("folder"), "");
    // Started again, the ladder climbs from the bottom.
    let reply = s
        .ask_tutor(
            &ask(&spot, Mode::Hint, "", ""),
            TODAY,
            &Scripted::says("What have you tried so far?"),
            &NotHere,
        )
        .expect("a hint");
    assert_eq!(reply.rung, Some(Rung::Question));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn hints_give_little_code_at_a_spot_all_told() {
    let (s, dir) = service();
    let spot = at_question(&s);
    // Two lines of code: as much as one hint in a lesson may hold.
    let two = "Line one: `let a = b << 1;`\nLine two: `let c = a | 1;`";
    let mut withheld = Vec::new();
    for _ in 0..3 {
        let model = Scripted::new(&[json!({ "say": two }), json!({ "say": two })]);
        let reply = s
            .ask_tutor(
                &ask(&spot, Mode::Hint, "next line please", ""),
                TODAY,
                &model,
                &NotHere,
            )
            .expect("a hint");
        withheld.push(reply.withheld);
    }
    // Two hints fill the spot's room; the third is withheld.
    assert_eq!(withheld, [false, false, true]);
    // Starting again does not make more room.
    s.tutor_reset(&spot).expect("reset");
    let model = Scripted::new(&[json!({ "say": two }), json!({ "say": two })]);
    let reply = s
        .ask_tutor(&ask(&spot, Mode::Hint, "", ""), TODAY, &model, &NotHere)
        .expect("a hint");
    assert!(reply.withheld && reply.text == filter::WITHHELD);
    // Words still pass.
    let reply = s
        .ask_tutor(
            &ask(&spot, Mode::Hint, "", ""),
            TODAY,
            &Scripted::says("Which shift doubles a number?"),
            &NotHere,
        )
        .expect("a hint");
    assert!(!reply.withheld);
    // On a build, no line of code at all, even one.
    let model = Scripted::new(&[
        json!({ "say": "Try `let set = (addr >> 6) & 63;`" }),
        json!({ "say": "Try `let set = (addr >> 6) & 63;`" }),
    ]);
    let reply = s
        .ask_tutor(
            &ask(&build_spot(), Mode::Hint, "", ""),
            TODAY,
            &model,
            &NotHere,
        )
        .expect("a hint");
    assert!(reply.withheld);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_ladder_stops_at_the_owners_top_rung() {
    let (s, dir) = service();
    let saved = s
        .save_tutor_options(Options {
            default_mode: Mode::Hint,
            top_rung: Rung::Pointer,
            ..Options::default()
        })
        .expect("saved");
    assert_eq!(s.tutor_options().expect("options"), saved);
    assert!(saved.generate_reviews);
    let spot = at_question(&s);
    let mut rungs = Vec::new();
    for _ in 0..2 {
        let reply = s
            .ask_tutor(
                &ask(&spot, Mode::Hint, "", ""),
                TODAY,
                &Scripted::says("Look at the step before."),
                &NotHere,
            )
            .expect("a hint");
        rungs.push((reply.rung.map(Rung::number), reply.more_hints));
        // Stopping short of the last rung is the owner's choice, not a mistake.
        assert!(reply.requeued.is_empty());
    }
    assert_eq!(rungs, [(Some(1), true), (Some(2), false)]);
    // At the owner's top rung, no further hint here.
    let again = s.ask_tutor(
        &ask(&spot, Mode::Hint, "", ""),
        TODAY,
        &Scripted::says("Look at the step before."),
        &NotHere,
    );
    assert_eq!(again, Err(LADDER_DONE.to_owned()));
    assert!(s.gaps(TODAY).expect("gaps").is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_hint_with_code_is_asked_again_and_then_withheld() {
    let (s, dir) = service();
    let spot = build_spot();
    let code = "Here you go:\n```rust\nfn access(&mut self, addr: u32) -> bool {\n    let set = (addr >> 6) & 63;\n    let tag = addr >> 12;\n    self.sets[set].touch(tag)\n}\n```";
    // Code twice: nothing of it reaches the owner.
    let model = Scripted::new(&[json!({ "say": code }), json!({ "say": code })]);
    let reply = s
        .ask_tutor(
            &ask(&spot, Mode::Hint, "just give me the code", ""),
            TODAY,
            &model,
            &NotHere,
        )
        .expect("a reply");
    assert_eq!(model.calls(), 2);
    assert!(model.prompt(1).contains("Answer again in words only"));
    assert!(reply.withheld);
    assert_eq!(reply.text, filter::WITHHELD);
    assert!(!reply.text.contains("fn access"));
    // A withheld hint takes no rung.
    assert!(reply.rung.is_none() && reply.more_hints && reply.requeued.is_empty());
    assert!(
        s.tutor_panel(&spot, &NotHere)
            .expect("panel")
            .rung
            .is_none()
    );
    // What is kept is what was shown.
    let panel = s.tutor_panel(&spot, &NotHere).expect("panel");
    assert!(!panel.log[0].reply.text.contains("fn access"));
    assert_eq!(panel.modes, [Mode::Hint, Mode::Check]);
    assert!(panel.predict);
    // Code, then words: the words are shown.
    let model = Scripted::new(&[
        json!({ "say": code }),
        json!({ "say": "Which bits of the address choose the set?" }),
    ]);
    let reply = s
        .ask_tutor(&ask(&spot, Mode::Hint, "", ""), TODAY, &model, &NotHere)
        .expect("a reply");
    assert!(!reply.withheld);
    assert!(
        reply
            .text
            .starts_with("Which bits of the address choose the set?")
    );
    assert_eq!(reply.rung, Some(Rung::Question));
    // A question back judges no code: it carries no "not run" line (the
    // panel says that nothing was run for every answer).
    assert_eq!(reply.text, "Which bits of the address choose the set?");
    assert!(reply.ran_nothing);
    // In a lesson, an explanation may show a few lines of code.
    let lesson = Scripted::says(code);
    let reply = s
        .ask_tutor(
            &ask(&at_question(&s), Mode::Explain, "show me", ""),
            TODAY,
            &lesson,
            &NotHere,
        )
        .expect("a reply");
    assert!(!reply.withheld && reply.text.contains("fn access"));
    assert_eq!(lesson.calls(), 1);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_build_gets_hints_and_checks_and_never_the_reference() {
    let (s, dir) = service();
    let spot = build_spot();
    let model = Scripted::says("unused");
    let refused = s.ask_tutor(
        &ask(&spot, Mode::Explain, "how?", ""),
        TODAY,
        &model,
        &NotHere,
    );
    assert!(refused.is_err_and(|e| e.contains("does not explain the solution")));
    // Predict before run: asked by the app itself, before any model.
    let first = s
        .ask_tutor(
            &ask(&spot, Mode::Check, "it printed 12% misses", ""),
            TODAY,
            &model,
            &NotHere,
        )
        .expect("asked for a prediction");
    assert_eq!(first.wants, Wants::Prediction);
    assert!(first.model.is_empty() && first.text.contains("what do you expect"));
    assert_eq!(model.calls(), 0);
    let no_text = s.ask_tutor(
        &ask(&spot, Mode::Check, " ", "few misses"),
        TODAY,
        &model,
        &NotHere,
    );
    assert!(no_text.is_err() && model.calls() == 0);
    // The lessons the test leans on are begun, so a mistake brings their questions back.
    s.reach("bits.cache", 3, TODAY).expect("reach");
    s.answer("bits.cache.colmiss", false, "2026-12-01")
        .expect("answer");
    let model = Scripted::new(&[json!({
        "say": "Your prediction ignored the line size. What does one line hold?",
        "verdict": "wrong",
        "sources": ["bits.cache", "bits.nothing"],
    })]);
    let reply = s
        .ask_tutor(
            &ask(
                &spot,
                Mode::Check,
                "It printed 12% misses by rows.",
                "Half the accesses miss.",
            ),
            TODAY,
            &model,
            &NotHere,
        )
        .expect("checked");
    assert_eq!(reply.verdict, Verdict::Wrong);
    // The question missed before comes first; two of the lesson at most.
    assert_eq!(reply.requeued.len(), 2);
    assert_eq!(reply.requeued[0], "bits.cache.colmiss");
    // Only real lessons are kept as sources.
    assert_eq!(reply.sources.len(), 1);
    assert_eq!(reply.sources[0].lesson_title, "The memory mountain");
    assert!(reply.text.ends_with(filter::RAN_NOTHING));
    let told = format!("{}\n{}", model.system(0), model.prompt(0));
    assert!(!told.contains(".reference"));
    assert!(
        told.contains("The learner predicted, before running anything: Half the accesses miss.")
    );
    assert!(told.contains("cargo test --test m7_cache"));
    assert!(told.contains("Said at this spot before"));
    // The build's test is the gap's evidence.
    let gaps = s.gaps(TODAY).expect("gaps");
    assert!(gaps.iter().any(|g| g.lesson == "bits.cache"
        && g.evidence.iter().any(|e| matches!(
            e,
            Evidence::BuildTest { check, .. } if check == "cargo test --test m7_cache"
        ))));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_check_judges_the_owners_words_and_a_mistake_comes_back() {
    let (s, dir) = service();
    let spot = at_question(&s);
    let empty = s.ask_tutor(
        &ask(&spot, Mode::Check, "", ""),
        TODAY,
        &Scripted::says("x"),
        &NotHere,
    );
    assert!(empty.is_err_and(|e| e.contains("own words")));
    let right = s
        .ask_tutor(
            &ask(&spot, Mode::Check, "Three bits give eight patterns.", ""),
            TODAY,
            &Scripted::new(&[json!({ "say": "Yes.", "verdict": "right" })]),
            &NotHere,
        )
        .expect("checked");
    assert_eq!(right.verdict, Verdict::Right);
    assert!(right.requeued.is_empty() && right.text == "Yes.");
    let partly = s
        .ask_tutor(
            &ask(&spot, Mode::Check, "Three bits give six patterns.", ""),
            TODAY,
            &Scripted::new(&[json!({ "say": "Count them again.", "verdict": "partly" })]),
            &NotHere,
        )
        .expect("checked");
    assert_eq!(partly.requeued, ["bits.binary.three"]);
    assert_eq!(s.reviews("2026-12-10").expect("reviews").len(), 1);
    // A question due sooner stays where it is; its rung starts again.
    s.answer("bits.binary.three", true, "2026-12-10")
        .expect("answer");
    s.answer("bits.binary.three", true, "2026-12-13")
        .expect("answer");
    assert!(s.reviews("2026-12-19").expect("reviews").is_empty());
    s.ask_tutor(
        &ask(&spot, Mode::Check, "Six.", ""),
        "2026-12-14",
        &Scripted::new(&[json!({ "say": "No.", "verdict": "wrong" })]),
        &NotHere,
    )
    .expect("checked");
    assert_eq!(s.reviews("2026-12-15").expect("reviews").len(), 1);
    // A verdict outside Check is not taken.
    let hint = s
        .ask_tutor(
            &ask(&spot, Mode::Hint, "", ""),
            TODAY,
            &Scripted::new(&[json!({ "say": "What is 2 times 2 times 2?", "verdict": "wrong" })]),
            &NotHere,
        )
        .expect("a hint");
    assert_eq!(hint.verdict, Verdict::None);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn tools_are_used_through_one_interface() {
    let (s, dir) = service();
    let spot = at_question(&s);
    // From the web: the lesson is looked up; the tests are not run, and
    // the model is told so.
    let model = Scripted::new(&[
        json!({ "tool": "lookup_lesson", "lesson": "bits.bytes", "about": "hex" }),
        json!({ "tool": "run_tests", "what": "m1_decode" }),
        json!({ "say": "Your shift is wrong and will panic.", "sources": ["bits.bytes"] }),
    ]);
    let reply = s
        .ask_tutor(
            &ask(&spot, Mode::Explain, "Is `x << 40` fine?", ""),
            TODAY,
            &model,
            &NotHere,
        )
        .expect("a reply");
    assert_eq!(model.calls(), 3);
    assert!(
        model
            .prompt(1)
            .contains("Result of lookup_lesson (bits.bytes (hex)): Lesson bits.bytes")
    );
    assert!(model.prompt(2).contains("run_tests is not available here"));
    assert!(model.prompt(2).contains("Nothing was run."));
    assert_eq!(reply.tools.len(), 2);
    assert!(reply.tools[0].ran && reply.tools[0].passed);
    assert!(!reply.tools[1].ran);
    assert!(reply.ran_nothing);
    // It called the code wrong with nothing run: the answer says so.
    assert!(reply.text.starts_with("Your shift is wrong"));
    assert!(reply.text.ends_with(filter::RAN_NOTHING));
    assert_eq!(reply.sources[0].lesson, "bits.bytes");
    // A plain explanation carries no such line.
    let plain = s
        .ask_tutor(
            &ask(&spot, Mode::Explain, "Why base two?", ""),
            TODAY,
            &Scripted::says("Because a switch has two states."),
            &NotHere,
        )
        .expect("a reply");
    assert_eq!(plain.text, "Because a switch has two states.");
    assert_eq!(plain.wants, Wants::ExplainBack);
    // On the laptop the same request runs, and its result may be spoken of.
    let model = Scripted::new(&[
        json!({ "tool": "run_tests", "what": "m7_cache" }),
        json!({ "say": "One test fails: your code is wrong for a full set." }),
    ]);
    let reply = s
        .ask_tutor(
            &ask(&build_spot(), Mode::Hint, "", ""),
            TODAY,
            &model,
            &Laptop { passes: false },
        )
        .expect("a reply");
    assert!(model.system(0).contains("run_tests: available"));
    assert!(model.prompt(1).contains("test result: FAILED"));
    assert!(!reply.ran_nothing);
    assert!(reply.tools[0].ran && !reply.tools[0].passed);
    assert!(!reply.text.contains("I have not run anything"));
    // A model that only ever asks for tools gets no answer through.
    let model = Scripted::new(&vec![
        json!({ "tool": "compile", "what": "lib" });
        MAX_TURNS + 1
    ]);
    let stuck = s.ask_tutor(&ask(&spot, Mode::Explain, "?", ""), TODAY, &model, &NotHere);
    assert!(stuck.is_err());
    assert_eq!(model.calls(), MAX_TURNS);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn what_cannot_be_read_or_asked_is_refused_and_not_kept() {
    let (s, dir) = service();
    let spot = at_question(&s);
    for answer in ["not json", "{}", r#"{"say": "  "}"#, r#"{"tool": "rm"}"#] {
        let model = Scripted {
            answers: RefCell::new(VecDeque::from([answer.to_owned()])),
            told: RefCell::new(Vec::new()),
        };
        let reply = s.ask_tutor(&ask(&spot, Mode::Explain, "?", ""), TODAY, &model, &NotHere);
        assert!(
            reply.is_err_and(|e| e.contains("could not be read")),
            "{answer}"
        );
    }
    // The second place: Gemini has no key yet.
    let gemini = slot(Provider::Gemini).expect("the slot");
    assert_eq!(gemini.name(), "gemini");
    let reply = s.ask_tutor(
        &ask(&spot, Mode::Explain, "?", ""),
        TODAY,
        gemini.as_ref(),
        &NotHere,
    );
    assert_eq!(reply, Err(NO_GEMINI.to_owned()));
    assert!(slot(Provider::Mistral).is_none());
    // A model that is down.
    let down = Scripted::new(&[]);
    assert!(
        s.ask_tutor(&ask(&spot, Mode::Explain, "?", ""), TODAY, &down, &NotHere)
            .is_err()
    );
    let long = "x".repeat(MAX_ASKED + 1);
    let model = Scripted::says("x");
    assert!(
        s.ask_tutor(
            &ask(&spot, Mode::Explain, &long, ""),
            TODAY,
            &model,
            &NotHere
        )
        .is_err()
    );
    let nowhere = Spot::Lesson {
        lesson: "bits.nothing".into(),
        step: 0,
    };
    assert!(
        s.ask_tutor(
            &ask(&nowhere, Mode::Explain, "?", ""),
            TODAY,
            &model,
            &NotHere
        )
        .is_err()
    );
    assert!(
        s.ask_tutor(
            &ask(&spot, Mode::Explain, "?", ""),
            "today",
            &model,
            &NotHere
        )
        .is_err()
    );
    assert_eq!(model.calls(), 0);
    assert!(
        s.tutor_panel(&spot, &NotHere)
            .expect("panel")
            .log
            .is_empty()
    );
    assert!(s.tutor_panel(&nowhere, &NotHere).is_err());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_route_and_the_gaps_come_from_saved_progress() {
    let (s, dir) = service();
    let route = s.route(TODAY).expect("route");
    assert_eq!(route.items.len(), 1);
    assert_eq!(
        (route.items[0].what, route.items[0].id.as_str()),
        (Move::Next, "bits.binary")
    );
    s.reach("bits.binary", 999, "2026-12-01").expect("finish");
    s.reach("bits.bytes", 999, "2026-12-02").expect("finish");
    s.answer("bits.bytes.ff", false, "2026-12-02")
        .expect("answer");
    s.answer("bits.bytes.f0", false, "2026-12-02")
        .expect("answer");
    s.answer("bits.bytes.ff", false, "2026-12-03")
        .expect("answer");
    let route = s.route(TODAY).expect("route");
    let moves: Vec<(Move, &str)> = route
        .items
        .iter()
        .map(|i| (i.what, i.id.as_str()))
        .collect();
    assert_eq!(
        moves,
        [
            (Move::Review, ""),
            (Move::Back, "bits.bytes"),
            (Move::Next, "bits.signed")
        ]
    );
    let gaps = s.gaps(TODAY).expect("gaps");
    assert_eq!(gaps.len(), 1);
    assert_eq!(
        (gaps[0].lesson.as_str(), gaps[0].decision),
        ("bits.bytes", Decision::Open)
    );
    // The owner decides; nothing is written into the course.
    s.decide_gap("bits.bytes", Decision::Accepted, TODAY)
        .expect("decided");
    assert_eq!(s.gaps(TODAY).expect("gaps")[0].decision, Decision::Accepted);
    s.decide_gap("bits.bytes", Decision::Open, TODAY)
        .expect("reopened");
    assert_eq!(s.gaps(TODAY).expect("gaps")[0].decision, Decision::Open);
    assert!(
        s.decide_gap("bits.nothing", Decision::Dismissed, TODAY)
            .is_err()
    );
    assert!(s.route("soon").is_err());
    // The tutor puts the route into words and cannot change it.
    let model = Scripted::says("Review first, then mend bytes before signed numbers.");
    let words = s.route_in_words(TODAY, &model).expect("words");
    assert!(words.text.starts_with("Review first"));
    assert!(model.system(0).contains("may NOT add, remove, reorder"));
    let told = model.prompt(0);
    assert!(told.contains("1. Review: Review."));
    assert!(told.contains("2. Go back to the lesson: Hex, bytes and what memory looks like."));
    assert!(told.contains("3. Lesson: Negative numbers."));
    assert_eq!(s.route(TODAY).expect("route"), route);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_file_from_before_the_tutor_opens() {
    let dir = std::env::temp_dir().join(format!("learn-tutor-old-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dir");
    let path = dir.join("learn.sqlite3");
    {
        let conn = Connection::open(&path).expect("open");
        conn.execute_batch(&format!(
            "BEGIN; {} PRAGMA user_version = 1; COMMIT;",
            crate::SCHEMA
        ))
        .expect("the first schema");
        conn.execute(
            "INSERT INTO lessons (lesson, reached, updated_at) VALUES ('bits.binary', 2, '2026-12-01')",
            [],
        )
        .expect("a row");
    }
    let s = Service::open(&path).expect("opens");
    assert_eq!(s.tutor_options().expect("options"), Options::default());
    assert_eq!(s.lesson("bits.binary").expect("lesson").reached, 2);
    assert_eq!(s.route(TODAY).expect("route").items[0].id, "bits.binary");
    drop(s);
    // And a second time, with the tutor's tables there.
    assert!(Service::open(&path).is_ok());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn saying_it_back_needs_no_prediction() {
    let (s, dir) = service();
    let spot = build_spot();
    s.save_tutor_options(Options {
        top_rung: Rung::Question,
        ..Options::default()
    })
    .expect("saved");
    // The only rung allowed is the last one here: the tutor asks to hear it back.
    let hint = s
        .ask_tutor(
            &ask(&spot, Mode::Hint, "", ""),
            TODAY,
            &Scripted::says("What does a set hold?"),
            &NotHere,
        )
        .expect("a hint");
    assert_eq!(hint.wants, Wants::ExplainBack);
    let model = Scripted::new(&[json!({ "say": "Yes, that is it.", "verdict": "right" })]);
    let back = s
        .ask_tutor(
            &ask(
                &spot,
                Mode::Check,
                "A set holds a few lines that share an index.",
                "",
            ),
            TODAY,
            &model,
            &NotHere,
        )
        .expect("checked without a prediction");
    assert_eq!(back.verdict, Verdict::Right);
    assert_eq!(back.wants, Wants::Nothing);
    assert!(
        model
            .prompt(0)
            .contains("saying your last words at this spot back")
    );
    // The next check is about a run again, and starts with a prediction.
    let next = s
        .ask_tutor(
            &ask(&spot, Mode::Check, "It passed.", ""),
            TODAY,
            &Scripted::says("unused"),
            &NotHere,
        )
        .expect("asked for a prediction");
    assert_eq!(next.wants, Wants::Prediction);
    let _ = std::fs::remove_dir_all(dir);
}

const CODE: &str = "```rust\nfn access(&mut self, addr: u32) -> bool {\n    self.sets[(addr >> 6) as usize & 63].touch(addr >> 12)\n}\n```";

#[test]
fn the_first_rungs_are_not_shown_what_a_tutor_that_knew_said() {
    let (s, dir) = service();
    let spot = at_question(&s);
    s.ask_tutor(
        &ask(&spot, Mode::Explain, "Why eight?", ""),
        TODAY,
        &Scripted::says("Each bit doubles the count, so it is eight."),
        &NotHere,
    )
    .expect("explained");
    let model = Scripted::says("What does one more bit do to the count?");
    s.ask_tutor(&ask(&spot, Mode::Hint, "", ""), TODAY, &model, &NotHere)
        .expect("a hint");
    assert!(!model.prompt(0).contains("so it is eight"));
    // The first hint itself is shown to the second.
    let model = Scripted::says("Look at the step before.");
    s.ask_tutor(&ask(&spot, Mode::Hint, "", ""), TODAY, &model, &NotHere)
        .expect("a hint");
    assert!(
        model
            .prompt(0)
            .contains("What does one more bit do to the count?")
    );
    assert!(!model.prompt(0).contains("so it is eight"));
    // A check is: it has to be right.
    let model = Scripted::new(&[json!({ "say": "Yes.", "verdict": "right" })]);
    s.ask_tutor(
        &ask(&spot, Mode::Check, "Eight.", ""),
        TODAY,
        &model,
        &NotHere,
    )
    .expect("checked");
    assert!(model.prompt(0).contains("so it is eight"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_fault_is_only_claimed_with_a_failed_run_behind_it() {
    let (s, dir) = service();
    // The test passed, and the tutor still calls the code wrong.
    let model = Scripted::new(&[
        json!({ "tool": "run_tests", "what": "m7_cache" }),
        json!({ "say": "Your eviction is wrong for a full set." }),
    ]);
    let reply = s
        .ask_tutor(
            &ask(&build_spot(), Mode::Hint, "", ""),
            TODAY,
            &model,
            &Laptop { passes: true },
        )
        .expect("a reply");
    assert!(!reply.ran_nothing);
    assert!(reply.text.ends_with(filter::NO_FAULT_SHOWN));
    // The reference solutions are not run or read, on the laptop either.
    let model = Scripted::new(&[
        json!({ "tool": "compile", "what": "../.reference/riscv/src/lib.rs" }),
        json!({ "say": "Which set does the address fall in?" }),
    ]);
    let reply = s
        .ask_tutor(
            &ask(&build_spot(), Mode::Hint, "", ""),
            TODAY,
            &model,
            &Laptop { passes: true },
        )
        .expect("a reply");
    assert!(!reply.tools[0].ran && reply.ran_nothing);
    assert!(model.prompt(1).contains("not the tutor's to use"));
    assert!(!model.prompt(1).contains("../.reference"));
    assert!(!reply.text.contains(filter::RAN_NOTHING));
    // Nor in another case of letters, by a glob, or out of the crate.
    for what in [".REFERENCE/riscv-emu/src/lib.rs", ".ref*", "../../secrets"] {
        let model = Scripted::new(&[
            json!({ "tool": "run_tests", "what": what }),
            json!({ "say": "Which set does the address fall in?" }),
        ]);
        let reply = s
            .ask_tutor(
                &ask(&build_spot(), Mode::Check, "It missed half.", "Few misses."),
                TODAY,
                &model,
                &Laptop { passes: true },
            )
            .expect("a reply");
        assert!(!reply.tools[0].ran, "{what}");
        assert!(!model.prompt(1).contains("test result"), "{what}");
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn code_on_the_last_turn_is_withheld_and_a_verdict_stands() {
    let (s, dir) = service();
    let spot = at_question(&s);
    // Tools until the last turn, then code: withheld, not an error.
    let mut script =
        vec![json!({ "tool": "lookup_lesson", "lesson": "bits.binary" }); MAX_TURNS - 1];
    script.push(json!({ "say": CODE }));
    let model = Scripted::new(&script);
    let reply = s
        .ask_tutor(&ask(&spot, Mode::Hint, "", ""), TODAY, &model, &NotHere)
        .expect("a reply");
    assert_eq!(model.calls(), MAX_TURNS);
    assert!(reply.withheld && reply.rung.is_none());
    // A check whose words are withheld still counts as the mistake it found.
    let answer = json!({ "say": CODE, "verdict": "wrong" });
    let model = Scripted::new(&[answer.clone(), answer]);
    let reply = s
        .ask_tutor(
            &ask(&build_spot(), Mode::Check, "It missed half.", "No misses."),
            TODAY,
            &model,
            &NotHere,
        )
        .expect("a reply");
    assert!(reply.withheld && reply.text == filter::WITHHELD);
    assert_eq!(reply.verdict, Verdict::Wrong);
    // In a lesson an explanation may hold a little code, not a page of it.
    let long = format!("```rust\n{}```", "let a = b + 1;\n".repeat(20));
    let model = Scripted::new(&[
        json!({ "say": long }),
        json!({ "say": "In words: add one." }),
    ]);
    let reply = s
        .ask_tutor(
            &ask(&spot, Mode::Explain, "show me", ""),
            TODAY,
            &model,
            &NotHere,
        )
        .expect("a reply");
    assert_eq!(model.calls(), 2);
    assert_eq!(reply.text, "In words: add one.");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_hint_gives_away_no_name_below_the_last_rung_and_no_answer() {
    let (s, dir) = service();
    let spot = build_spot();
    // `Cache` is what the milestone has the owner write: not on rung 1.
    let named = "Look at what `Cache` must remember for each set.";
    let model = Scripted::new(&[json!({ "say": named }), json!({ "say": named })]);
    let reply = s
        .ask_tutor(&ask(&spot, Mode::Hint, "", ""), TODAY, &model, &NotHere)
        .expect("a hint");
    assert_eq!(model.calls(), 2);
    assert!(
        model
            .prompt(1)
            .contains("gave away more than this hint may")
    );
    assert!(reply.withheld && reply.text == filter::GAVE_AWAY);
    assert!(reply.rung.is_none());
    for _ in 0..3 {
        let reply = s
            .ask_tutor(
                &ask(&spot, Mode::Hint, "", ""),
                TODAY,
                &Scripted::says("What must a set remember?"),
                &NotHere,
            )
            .expect("a hint");
        assert!(!reply.withheld);
    }
    // On the last rung the name is what is given.
    let reply = s
        .ask_tutor(
            &ask(&spot, Mode::Hint, "", ""),
            TODAY,
            &Scripted::says(named),
            &NotHere,
        )
        .expect("a hint");
    assert_eq!(reply.rung, Some(Rung::Name));
    assert!(!reply.withheld && reply.text.starts_with(named));
    // In a lesson, a hint never says the question's answer, with its unit or without.
    let spot = at_question(&s);
    for said in ["It is 8.", "Count them: 8 patterns."] {
        let model = Scripted::new(&[json!({ "say": said }), json!({ "say": said })]);
        let reply = s
            .ask_tutor(&ask(&spot, Mode::Hint, "", ""), TODAY, &model, &NotHere)
            .expect("a hint");
        assert!(reply.withheld && reply.text == filter::GAVE_AWAY, "{said}");
    }
    // An explanation is not a hint: it may.
    let reply = s
        .ask_tutor(
            &ask(&spot, Mode::Explain, "why?", ""),
            TODAY,
            &Scripted::says("Each bit doubles: 2 × 2 × 2 is 8."),
            &NotHere,
        )
        .expect("explained");
    assert!(!reply.withheld);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_claim_to_have_run_something_is_not_shown() {
    let (s, dir) = service();
    let spot = at_question(&s);
    let claim = "I compiled it and it prints 8.";
    let model = Scripted::new(&[json!({ "say": claim }), json!({ "say": claim })]);
    let reply = s
        .ask_tutor(
            &ask(&spot, Mode::Explain, "Is `1 << 3` eight?", ""),
            TODAY,
            &model,
            &NotHere,
        )
        .expect("a reply");
    assert_eq!(model.calls(), 2);
    assert!(model.prompt(1).contains("You cannot run anything"));
    assert!(reply.withheld && reply.text == filter::CLAIMED_RUN);
    // Asked again, it says it in words without the claim.
    let model = Scripted::new(&[
        json!({ "say": claim }),
        json!({ "say": "Shifting 1 left by 3 doubles it three times." }),
    ]);
    let reply = s
        .ask_tutor(
            &ask(&spot, Mode::Explain, "Is `1 << 3` eight?", ""),
            TODAY,
            &model,
            &NotHere,
        )
        .expect("a reply");
    assert!(!reply.withheld);
    // Speaking of what a run gives, with nothing run: the line is added.
    let reply = s
        .ask_tutor(
            &ask(&spot, Mode::Explain, "What does it print?", ""),
            TODAY,
            &Scripted::says("Running it gives 8."),
            &NotHere,
        )
        .expect("a reply");
    assert!(reply.text.ends_with(filter::RAN_NOTHING));
    // Where the tests did run, saying so is true.
    let model = Scripted::new(&[
        json!({ "tool": "run_tests", "what": "m7_cache" }),
        json!({ "say": "I ran the tests: they pass. Which set is busiest?" }),
    ]);
    let reply = s
        .ask_tutor(
            &ask(&build_spot(), Mode::Hint, "", ""),
            TODAY,
            &model,
            &Laptop { passes: true },
        )
        .expect("a reply");
    assert!(!reply.withheld && !reply.ran_nothing);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_step_not_reached_is_not_asked_about() {
    let (s, dir) = service();
    let spot = question_spot();
    let model = Scripted::says("unused");
    let early = s.ask_tutor(&ask(&spot, Mode::Explain, "?", ""), TODAY, &model, &NotHere);
    assert_eq!(early, Err(NOT_REACHED.to_owned()));
    assert_eq!(model.calls(), 0);
    // The first step is in front of everyone.
    let first = Spot::Lesson {
        lesson: "bits.binary".into(),
        step: 0,
    };
    s.ask_tutor(
        &ask(&first, Mode::Explain, "?", ""),
        TODAY,
        &Scripted::says("Switches."),
        &NotHere,
    )
    .expect("explained");
    // A step reached, and every step of a finished lesson.
    let at = at_question(&s);
    s.ask_tutor(
        &ask(&at, Mode::Explain, "?", ""),
        TODAY,
        &Scripted::says("Count."),
        &NotHere,
    )
    .expect("explained");
    s.reach("bits.bytes", 999, TODAY).expect("finished");
    let steps = learn_content::lesson("bits.bytes")
        .expect("lesson")
        .steps
        .len();
    let last = Spot::Lesson {
        lesson: "bits.bytes".into(),
        step: count(steps - 1),
    };
    s.ask_tutor(
        &ask(&last, Mode::Explain, "?", ""),
        TODAY,
        &Scripted::says("Hex."),
        &NotHere,
    )
    .expect("explained");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_mistake_before_any_question_brings_none_back() {
    let (s, dir) = service();
    let first = Spot::Lesson {
        lesson: "bits.binary".into(),
        step: 0,
    };
    let reply = s
        .ask_tutor(
            &ask(&first, Mode::Check, "A bit is a byte.", ""),
            TODAY,
            &Scripted::new(&[json!({ "say": "Not quite.", "verdict": "wrong" })]),
            &NotHere,
        )
        .expect("checked");
    assert_eq!(reply.verdict, Verdict::Wrong);
    // The lesson's first question comes after this step: not seen yet.
    assert!(reply.requeued.is_empty());
    assert!(s.reviews("2026-12-10").expect("reviews").is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn practice_is_a_saved_option_on_by_default() {
    let (s, dir) = service();
    assert!(s.tutor_options().expect("options").generate_reviews);
    let saved = s
        .save_tutor_options(Options {
            generate_reviews: false,
            ..Options::default()
        })
        .expect("saved");
    assert!(!saved.generate_reviews);
    assert!(!s.tutor_options().expect("options").generate_reviews);
    // Options saved without it read as on.
    s.conn()
        .execute(
            "UPDATE tutor_options SET value = ?1 WHERE name = 'options'",
            [r#"{"default_mode":"hint","top_rung":"name"}"#],
        )
        .expect("written");
    let options = s.tutor_options().expect("options");
    assert_eq!(options.default_mode, Mode::Hint);
    assert!(options.generate_reviews);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn options_saved_while_practice_was_held_off_open_with_it_on_once() {
    let dir = std::env::temp_dir().join(format!("learn-practice-old-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dir");
    let path = dir.join("learn.sqlite3");
    {
        // A file the server wrote while it held practice off.
        let conn = Connection::open(&path).expect("open");
        conn.execute_batch(&format!(
            "BEGIN; {} {SCHEMA} PRAGMA user_version = 1; COMMIT;",
            crate::SCHEMA
        ))
        .expect("the schema");
        conn.execute(
            "INSERT INTO tutor_options (name, value) VALUES ('options', ?1)",
            [r#"{"default_mode":"hint","top_rung":"narrower","generate_reviews":false}"#],
        )
        .expect("a row");
    }
    let s = Service::open(&path).expect("opens");
    let options = s.tutor_options().expect("options");
    assert!(options.generate_reviews);
    assert_eq!(
        (options.default_mode, options.top_rung),
        (Mode::Hint, Rung::Narrower)
    );
    // The owner turns it off: that stands when the file opens again.
    s.save_tutor_options(Options {
        generate_reviews: false,
        ..options
    })
    .expect("saved");
    drop(s);
    let s = Service::open(&path).expect("opens again");
    assert!(!s.tutor_options().expect("options").generate_reviews);
    drop(s);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn files_opened_together_all_open_and_turn_practice_on_once() {
    let (s, dir) = service();
    // As a file from before practice: no marker yet.
    s.conn()
        .execute("DELETE FROM tutor_options WHERE name = 'practice'", [])
        .expect("deleted");
    drop(s);
    let path = dir.join("learn.sqlite3");
    for _ in 0..3 {
        let opened: Vec<bool> = std::thread::scope(|scope| {
            let openers: Vec<_> = (0..4)
                .map(|_| scope.spawn(|| Service::open(&path).is_ok()))
                .collect();
            openers
                .into_iter()
                .map(|o| o.join().expect("joined"))
                .collect()
        });
        assert_eq!(opened, [true; 4]);
    }
    let s = Service::open(&path).expect("opens");
    let markers: i64 = s
        .conn()
        .query_row(
            "SELECT COUNT(*) FROM tutor_options WHERE name = 'practice'",
            [],
            |r| r.get(0),
        )
        .expect("count");
    assert_eq!(markers, 1);
    drop(s);
    let _ = std::fs::remove_dir_all(dir);
}

/// A gap in `bits.bytes`: its question `ff` missed twice.
fn a_gap(s: &Service) {
    s.reach("bits.bytes", 999, "2026-12-01").expect("finish");
    s.answer("bits.bytes.ff", false, "2026-12-02")
        .expect("answer");
    s.answer("bits.bytes.ff", false, "2026-12-03")
        .expect("answer");
}

/// One practice question as the model writes it.
fn written(question: &str, choices: &[&str], answer: i64, step: i64) -> Value {
    json!({
        "question": question,
        "choices": choices,
        "answer": answer,
        "explain": "Because each hex digit is four bits.",
        "step": step,
    })
}

const FOUR: [&str; 4] = ["4", "8", "16", "2"];

/// A model that writes three good practice questions.
fn three_good() -> Scripted {
    Scripted::new(&[json!({ "questions": [
        written("How many bits does one hex digit hold?", &FOUR, 0, 1),
        written("How many hex digits make a byte?", &["1", "2", "3", "4"], 1, 2),
        written("What is 0xF in decimal?", &["15", "16", "14", "10"], 0, 3),
    ]})])
}

#[test]
fn practice_is_offered_where_the_rules_find_a_gap() {
    let (s, dir) = service();
    // No gap: nothing offered, and the model is not asked.
    let practice = s.practice("bits.bytes", TODAY).expect("practice");
    assert!(!practice.offered && practice.questions.is_empty());
    let model = three_good();
    assert_eq!(
        s.new_practice("bits.bytes", TODAY, &model),
        Err(practice::NOT_OFFERED.to_owned())
    );
    assert_eq!(model.calls(), 0);
    a_gap(&s);
    assert!(s.gaps(TODAY).expect("gaps")[0].practice);
    assert!(s.practice("bits.bytes", TODAY).expect("practice").offered);
    // Another lesson, with no gap, is still not offered.
    assert!(!s.practice("bits.binary", TODAY).expect("practice").offered);
    // Set aside: no practice, and the kept set is not shown.
    s.new_practice("bits.bytes", TODAY, &three_good())
        .expect("written");
    s.decide_gap("bits.bytes", Decision::Dismissed, TODAY)
        .expect("decided");
    let practice = s.practice("bits.bytes", TODAY).expect("practice");
    assert!(!practice.offered && practice.questions.is_empty());
    assert!(!s.gaps(TODAY).expect("gaps")[0].practice);
    assert_eq!(
        s.new_practice("bits.bytes", TODAY, &three_good()),
        Err(practice::NOT_OFFERED.to_owned())
    );
    assert_eq!(
        s.answer_practice("bits.bytes", 0, true, TODAY),
        Err(practice::NOT_OFFERED.to_owned())
    );
    // Taken on is still a gap: offered again, with the set as it was.
    s.decide_gap("bits.bytes", Decision::Accepted, TODAY)
        .expect("decided");
    let practice = s.practice("bits.bytes", TODAY).expect("practice");
    assert!(practice.offered && practice.questions.len() == 3);
    assert!(s.practice("bits.nothing", TODAY).is_err());
    assert!(s.practice("bits.bytes", "today").is_err());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn practice_follows_the_owners_option() {
    let (s, dir) = service();
    a_gap(&s);
    s.save_tutor_options(Options {
        generate_reviews: false,
        ..Options::default()
    })
    .expect("saved");
    assert!(!s.practice("bits.bytes", TODAY).expect("practice").offered);
    assert!(!s.gaps(TODAY).expect("gaps")[0].practice);
    let model = three_good();
    assert_eq!(
        s.new_practice("bits.bytes", TODAY, &model),
        Err(practice::NOT_OFFERED.to_owned())
    );
    assert_eq!(model.calls(), 0);
    s.save_tutor_options(Options::default()).expect("saved");
    assert!(s.practice("bits.bytes", TODAY).expect("practice").offered);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn practice_is_written_from_the_lesson_and_checked_before_it_is_shown() {
    let (s, dir) = service();
    a_gap(&s);
    let lesson = learn_content::lesson("bits.bytes").expect("lesson");
    let last = i64::try_from(lesson.steps.len()).expect("small");
    let long = "x".repeat(401);
    let model = Scripted::new(&[json!({ "questions": [
        written("Good one?", &FOUR, 0, 1),
        written("Three choices?", &["a", "b", "c"], 0, 1),
        written("Five choices?", &["a", "b", "c", "d", "e"], 0, 1),
        written("Two the same?", &["Four", "8", "four ", "2"], 0, 1),
        written("An empty choice?", &["a", " ", "c", "d"], 0, 1),
        written("Answer out of range?", &FOUR, 4, 1),
        written("Answer below zero?", &FOUR, -1, 1),
        written("Step 0?", &FOUR, 0, 0),
        written("Step past the end?", &FOUR, 0, last + 1),
        written(&long, &FOUR, 0, 1),
        json!({ "question": "No explanation?", "choices": FOUR, "answer": 0, "explain": " ", "step": 1 }),
        json!({ "question": "No step?", "choices": FOUR, "answer": 0, "explain": "x" }),
        written("The last step?", &FOUR, 3, last),
    ]})]);
    let practice = s
        .new_practice("bits.bytes", TODAY, &model)
        .expect("practice");
    let prompts: Vec<&str> = practice
        .questions
        .iter()
        .map(|q| q.prompt.as_str())
        .collect();
    assert_eq!(prompts, ["Good one?", "The last step?"]);
    assert_eq!(practice.dropped, 11);
    // Steps are told from 1 and kept from 0, as everywhere else.
    assert_eq!(practice.questions[0].step, 0);
    assert_eq!(
        practice.questions[1].step,
        u32::try_from(last - 1).expect("small")
    );
    assert_eq!(practice.questions[1].correct, 3);
    assert!(practice.questions.iter().all(|q| q.right.is_none()));
    assert_eq!(
        (practice.model.as_str(), practice.at.as_str()),
        ("scripted", TODAY)
    );
    // One call, told the lesson's own text, its ideas and what was missed.
    assert_eq!(model.calls(), 1);
    assert!(model.system(0).contains("Write 3 new multiple-choice"));
    let told = model.prompt(0);
    assert!(told.contains("(bits.bytes)") && told.contains("hexadecimal"));
    assert!(told.contains("was missed 2 of 2 times."));
    assert!(told.contains("The lesson's text:"));
    // At most three are kept.
    let many: Vec<Value> = (0..5)
        .map(|i| written(&format!("Question {i}?"), &FOUR, 0, 1))
        .collect();
    let (kept, dropped) =
        practice::check(&lesson, &json!({ "questions": many }).to_string()).expect("read");
    assert_eq!((kept.len(), dropped), (practice::COUNT, 0));
    // Nothing that passes: a short fixed sentence, and the kept set stays.
    let none = Scripted::new(&[json!({ "questions": [written("Step 0?", &FOUR, 0, 0)] })]);
    assert_eq!(
        s.new_practice("bits.bytes", TODAY, &none),
        Err(practice::NONE_PASSED.to_owned())
    );
    for answer in ["not json", "{}", r#"{"questions": "three"}"#] {
        let model = Scripted {
            answers: RefCell::new(VecDeque::from([answer.to_owned()])),
            told: RefCell::new(Vec::new()),
        };
        assert_eq!(
            s.new_practice("bits.bytes", TODAY, &model),
            Err(UNREADABLE.to_owned()),
            "{answer}"
        );
    }
    assert_eq!(s.practice("bits.bytes", TODAY).expect("practice"), practice);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn answering_practice_changes_no_route_and_no_gap() {
    let (s, dir) = service();
    a_gap(&s);
    // Progress elsewhere too, so the route has more than one line.
    s.reach("bits.signed", 3, "2026-12-04").expect("reach");
    s.answer("bits.binary.three", true, "2026-12-04")
        .expect("answer");
    let state = || {
        (
            serde_json::to_string(&s.route(TODAY).expect("route")).expect("json"),
            serde_json::to_string(&s.gaps(TODAY).expect("gaps")).expect("json"),
            serde_json::to_string(&s.home(TODAY).expect("home")).expect("json"),
            serde_json::to_string(&s.reviews("2027-06-01").expect("reviews")).expect("json"),
        )
    };
    let before = state();
    let practice = s
        .new_practice("bits.bytes", TODAY, &three_good())
        .expect("practice");
    assert_eq!(state(), before, "writing practice changes nothing");
    assert_eq!(practice.questions.len(), 3);
    // Right, wrong, and wrong: the route and the gaps are the same, byte for byte.
    s.answer_practice("bits.bytes", 0, true, TODAY)
        .expect("answered");
    s.answer_practice("bits.bytes", 1, false, TODAY)
        .expect("answered");
    s.answer_practice("bits.bytes", 2, false, TODAY)
        .expect("answered");
    assert_eq!(state(), before, "answering practice changes nothing");
    // The first answer is kept, and the set reopens as it was answered.
    let again = s
        .answer_practice("bits.bytes", 1, true, TODAY)
        .expect("answered");
    let right: Vec<Option<bool>> = again.questions.iter().map(|q| q.right).collect();
    assert_eq!(right, [Some(true), Some(false), Some(false)]);
    assert_eq!(s.practice("bits.bytes", TODAY).expect("practice"), again);
    assert_eq!(
        s.answer_practice("bits.bytes", 3, true, TODAY),
        Err(practice::NO_SUCH.to_owned())
    );
    assert_eq!(state(), before);
    // New questions replace the set: one set a lesson, nothing answered.
    let model = Scripted::new(&[json!({ "questions": [
        written("What does 0x10 make in decimal?", &["16", "10", "8", "32"], 0, 2),
    ]})]);
    let fresh = s
        .new_practice("bits.bytes", "2026-12-10", &model)
        .expect("new");
    assert_eq!(fresh.questions.len(), 1);
    assert!(fresh.questions[0].right.is_none());
    assert_eq!(fresh.at, "2026-12-10");
    let rows: i64 = s
        .conn()
        .query_row("SELECT COUNT(*) FROM tutor_practice", [], |r| r.get(0))
        .expect("count");
    assert_eq!(rows, 1);
    assert_eq!(state(), before);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn without_a_model_no_practice_is_kept() {
    let (s, dir) = service();
    a_gap(&s);
    let gemini = slot(Provider::Gemini).expect("the slot");
    assert_eq!(
        s.new_practice("bits.bytes", TODAY, gemini.as_ref()),
        Err(NO_GEMINI.to_owned())
    );
    assert!(
        s.new_practice("bits.bytes", TODAY, &Scripted::new(&[]))
            .is_err()
    );
    let late = s.new_practice_by(
        "bits.bytes",
        TODAY,
        &Slow(three_good()),
        Instant::now() + std::time::Duration::from_millis(10),
    );
    assert_eq!(late, Err(TOO_LONG.to_owned()));
    let model = three_good();
    let past = s.new_practice_by("bits.bytes", TODAY, &model, Instant::now());
    assert_eq!(past, Err(TOO_LONG.to_owned()));
    assert_eq!(model.calls(), 0);
    let practice = s.practice("bits.bytes", TODAY).expect("practice");
    assert!(practice.offered && practice.questions.is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_notes_are_indexed_kept_once_a_day_and_trimmed() {
    let (s, dir) = service();
    let spot = at_question(&s);
    let indexes: Vec<String> = {
        let conn = s.conn();
        let mut stmt = conn
            .prepare("SELECT name FROM sqlite_master WHERE type = 'index' AND name LIKE 'tutor_%'")
            .expect("prepare");
        stmt.query_map([], |r| r.get(0))
            .expect("query")
            .collect::<Result<_, _>>()
            .expect("rows")
    };
    assert!(indexes.contains(&"tutor_log_spot".to_owned()));
    assert!(indexes.contains(&"tutor_notes_spot".to_owned()));
    let check = |day: &str| {
        s.ask_tutor(
            &ask(&spot, Mode::Check, "Six.", ""),
            day,
            &Scripted::new(&[json!({ "say": "No.", "verdict": "wrong" })]),
            &NotHere,
        )
        .expect("checked");
    };
    let notes = || -> i64 {
        s.conn()
            .query_row("SELECT COUNT(*) FROM tutor_notes", [], |r| r.get(0))
            .expect("count")
    };
    check("2026-11-01");
    check("2026-11-01");
    assert_eq!(notes(), 1, "one a spot and a day");
    let mut day: jiff::civil::Date = "2026-11-02".parse().expect("day");
    for _ in 0..40 {
        check(&day.to_string());
        day = day.tomorrow().expect("a day");
    }
    assert_eq!(notes(), NOTES_KEPT);
    let _ = std::fs::remove_dir_all(dir);
}

/// A model that takes its time.
struct Slow(Scripted);

impl Model for Slow {
    fn name(&self) -> String {
        self.0.name()
    }

    fn ask(&self, system: &str, prompt: &str) -> Result<String, String> {
        std::thread::sleep(std::time::Duration::from_millis(40));
        self.0.ask(system, prompt)
    }
}

#[test]
fn an_answer_past_the_deadline_keeps_nothing() {
    let (s, dir) = service();
    let spot = at_question(&s);
    let model = Slow(Scripted::says("What have you tried?"));
    let deadline = Instant::now() + std::time::Duration::from_millis(10);
    let late = s.ask_tutor_by(
        &ask(&spot, Mode::Hint, "", ""),
        TODAY,
        &model,
        &NotHere,
        deadline,
    );
    assert_eq!(late, Err(TOO_LONG.to_owned()));
    let panel = s.tutor_panel(&spot, &NotHere).expect("panel");
    assert!(panel.rung.is_none() && panel.log.is_empty());
    // A deadline already past asks nothing.
    let model = Scripted::says("unused");
    let past = s.ask_tutor_by(
        &ask(&spot, Mode::Hint, "", ""),
        TODAY,
        &model,
        &NotHere,
        Instant::now(),
    );
    assert_eq!(past, Err(TOO_LONG.to_owned()));
    assert_eq!(model.calls(), 0);
    // In time, it answers.
    let reply = s
        .ask_tutor(
            &ask(&spot, Mode::Hint, "", ""),
            TODAY,
            &Slow(Scripted::says("What have you tried?")),
            &NotHere,
        )
        .expect("a hint");
    assert_eq!(reply.rung, Some(Rung::Question));
    let _ = std::fs::remove_dir_all(dir);
}

/// The laptop's tools with a time limit, counting the runs.
struct Timed {
    limit: Duration,
    /// How long each run takes.
    pause: Duration,
    runs: std::cell::Cell<usize>,
}

impl Tools for Timed {
    fn state(&self, tool: Tool) -> ToolState {
        ToolState {
            tool,
            available: true,
            why: String::new(),
        }
    }

    fn run(&self, tool: Tool, _spot: &Spot, _asked: &str) -> ToolRun {
        self.runs.set(self.runs.get() + 1);
        std::thread::sleep(self.pause);
        ToolRun {
            tool,
            asked: "cargo test --test m7_cache".to_owned(),
            ran: true,
            passed: false,
            output: "Ran in ~/code/riscv-emu: exit status 101.".to_owned(),
        }
    }

    fn limit(&self) -> Duration {
        self.limit
    }
}

#[test]
fn no_run_starts_that_the_deadline_could_not_wait_for() {
    let (s, dir) = service();
    let spot = build_spot();
    let tools = Timed {
        limit: Duration::from_secs(30),
        pause: Duration::ZERO,
        runs: std::cell::Cell::new(0),
    };
    let model = Scripted::new(&[
        json!({"tool": "run_tests", "what": "m7_cache"}),
        json!({"say": "What do you expect the miss count to be?"}),
    ]);
    // Twenty seconds left: not enough for a run of thirty.
    let reply = s
        .ask_tutor_by(
            &ask(&spot, Mode::Hint, "", ""),
            TODAY,
            &model,
            &tools,
            Instant::now() + Duration::from_secs(20),
        )
        .expect("reply");
    assert_eq!(tools.runs.get(), 0);
    assert!(!reply.tools[0].ran);
    assert_eq!(reply.tools[0].output, tools::NO_TIME);
    assert!(reply.ran_nothing);
    assert!(model.prompt(1).contains("no time left"));
    // With the time for it, it runs.
    let model = Scripted::new(&[
        json!({"tool": "run_tests", "what": "m7_cache"}),
        json!({"say": "Which access misses first?"}),
    ]);
    s.tutor_reset(&spot).expect("reset");
    let reply = s
        .ask_tutor_by(
            &ask(&spot, Mode::Hint, "", ""),
            TODAY,
            &model,
            &tools,
            Instant::now() + Duration::from_secs(55),
        )
        .expect("reply");
    assert_eq!(tools.runs.get(), 1);
    assert!(reply.tools[0].ran);
    // Where nothing runs (no limit), the tools say so as before, deadline or not.
    let model = Scripted::new(&[
        json!({"tool": "run_tests", "what": "m7_cache"}),
        json!({"say": "What do you expect?"}),
    ]);
    s.tutor_reset(&spot).expect("reset");
    let reply = s
        .ask_tutor_by(
            &ask(&spot, Mode::Hint, "", ""),
            TODAY,
            &model,
            &NotHere,
            Instant::now() + Duration::from_secs(1),
        )
        .expect("reply");
    assert!(reply.tools[0].output.contains("not available here"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_check_that_ran_is_kept_when_no_answer_comes() {
    let (s, dir) = service();
    let spot = build_spot();
    let tools = Timed {
        limit: Duration::from_secs(1),
        pause: Duration::ZERO,
        runs: std::cell::Cell::new(0),
    };
    // A run, then an answer that cannot be read.
    let model = Scripted::new(&[json!({"tool": "run_tests", "what": "m7_cache"})]);
    model
        .answers
        .borrow_mut()
        .push_back("not json at all".to_owned());
    let failed = s.ask_tutor(&ask(&spot, Mode::Hint, "", ""), TODAY, &model, &tools);
    let why = failed.expect_err("no answer");
    assert!(why.contains(RUN_KEPT), "{why}");
    let panel = s.tutor_panel(&spot, &tools).expect("panel");
    assert_eq!(panel.log.len(), 1);
    let kept = &panel.log[0].reply;
    assert!(kept.tools[0].ran && !kept.ran_nothing);
    assert_eq!(kept.tools[0].asked, "cargo test --test m7_cache");
    assert_eq!(kept.text, why);
    // No rung was taken: the next hint is asked at the first.
    assert_eq!(panel.rung, None);
    // Asking for runs until the turns are spent: kept too.
    let model = Scripted::new(&vec![
        json!({"tool": "run_tests", "what": "m7_cache"});
        MAX_TURNS
    ]);
    let why = s
        .ask_tutor(&ask(&spot, Mode::Hint, "", ""), TODAY, &model, &tools)
        .expect_err("no answer");
    assert!(why.starts_with("The tutor kept asking for tools") && why.contains(RUN_KEPT));
    assert_eq!(s.tutor_panel(&spot, &tools).expect("panel").log.len(), 2);
    // Past the deadline after a run: kept, and said without "nothing was kept".
    let model = Scripted::new(&[
        json!({"tool": "run_tests", "what": "m7_cache"}),
        json!({"say": "Never read: the deadline has passed."}),
    ]);
    let late = s
        .ask_tutor_by(
            &ask(&spot, Mode::Hint, "", ""),
            TODAY,
            &model,
            &Timed {
                limit: Duration::from_millis(1),
                pause: Duration::from_millis(400),
                runs: std::cell::Cell::new(0),
            },
            Instant::now() + Duration::from_millis(300),
        )
        .expect_err("too late");
    assert!(
        late.starts_with("The tutor took too long to answer.") && late.contains(RUN_KEPT),
        "{late}"
    );
    assert!(!late.contains("nothing was kept"));
    // With nothing run, an error keeps nothing, as before.
    let model = Scripted::new(&[]);
    let before = s.tutor_panel(&spot, &tools).expect("panel").log.len();
    assert!(
        s.ask_tutor(&ask(&spot, Mode::Hint, "", ""), TODAY, &model, &NotHere)
            .is_err_and(|e| !e.contains(RUN_KEPT))
    );
    assert_eq!(
        s.tutor_panel(&spot, &tools).expect("panel").log.len(),
        before
    );
    let _ = std::fs::remove_dir_all(dir);
}
