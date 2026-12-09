//! The tutor: two jobs done by rules ([`rules`]: the route, and the gaps
//! with what shows them), and a live helper in three modes (explain,
//! hint, check) that points back into the fixed lessons.
//!
//! What is decided in code and not by the model: the route and the gaps;
//! the rung of a hint ([`ladder`]); what a hint may hold ([`filter`]);
//! what the model is told ([`context`], rebuilt from Learn's data on each
//! call); which tools exist here ([`tools`]); that a check starts with a
//! prediction; that a judgement of code no tool ran says so; and which
//! fact-checked questions a mistake brings back for review.
//!
//! The model is behind [`Model`]: the server gives a Mistral one, and
//! [`Gemini`] keeps the second place until there is a key for it.

pub mod context;
pub mod filter;
pub mod ladder;
pub mod rules;
pub mod tools;

use std::collections::{BTreeMap, BTreeSet};

use jiff::ToSpan;
use learn_types::tutor::{
    Ask, Decision, Exchange, Gap, Mode, Options, Panel, Provider, Reply, Route, Rung, Source, Spot,
    Tool, ToolRun, Verdict, Wants,
};
use learn_types::{Lesson, Step};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;

use self::context::{Asked, MAX_ASKED, Place};
use self::rules::{Answered, Note, NoteKind, Progress, Seen};
use self::tools::Tools;
use crate::{Res, Service, count, day, db, lesson_of};

/// The tutor's own tables, beside the progress. Made when missing, so a
/// file from before the tutor opens as it is.
pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS tutor_options (
    name TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS tutor_ladder (
    spot TEXT PRIMARY KEY,
    rung INTEGER NOT NULL,
    at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS tutor_log (
    id INTEGER PRIMARY KEY,
    spot TEXT NOT NULL,
    at TEXT NOT NULL,
    asked TEXT NOT NULL,
    reply TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS tutor_notes (
    id INTEGER PRIMARY KEY,
    at TEXT NOT NULL,
    spot TEXT NOT NULL,
    kind TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS tutor_gaps (
    lesson TEXT PRIMARY KEY,
    decision TEXT NOT NULL,
    at TEXT NOT NULL
);
";

/// Times the model is asked for one answer, tool requests included.
const MAX_TURNS: usize = 4;
/// Exchanges kept for one spot.
const LOG_KEPT: i64 = 30;
/// Questions one mistake brings back for review, at most.
const MAX_REQUEUED: usize = 4;
/// Characters of a tool's output the model is given.
const MAX_TOOL_PROMPT: usize = 2_000;
/// Characters of a tool's output kept in a reply.
const MAX_TOOL_OUTPUT: usize = 600;

/// A model that answers one prompt with a JSON object. Which one is the
/// owner's choice ([`Provider`]); the tutor's rules do not depend on it.
pub trait Model {
    /// Its name, shown under what it wrote.
    fn name(&self) -> String;

    /// One turn: the answer's text, or a short reason for the owner.
    fn ask(&self, system: &str, prompt: &str) -> Result<String, String>;
}

/// The place kept for Gemini: it has no key and no client yet.
#[derive(Clone, Copy, Debug, Default)]
pub struct Gemini;

/// What choosing Gemini answers until it has a key.
pub const NO_GEMINI: &str =
    "Gemini has no key yet, so it cannot answer. Choose Mistral in the tutor's options.";

impl Model for Gemini {
    fn name(&self) -> String {
        "gemini".to_owned()
    }

    fn ask(&self, _system: &str, _prompt: &str) -> Result<String, String> {
        Err(NO_GEMINI.to_owned())
    }
}

/// What the model answered: a tool to use, or its words.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Said {
    Tool {
        tool: Tool,
        lesson: String,
        what: String,
    },
    Words {
        say: String,
        sources: Vec<String>,
        verdict: Verdict,
    },
}

fn text_of(value: &Value, name: &str) -> String {
    value
        .get(name)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_owned()
}

/// Read the model's JSON. Anything else is refused: the answer is never
/// guessed at.
fn parse(answer: &str) -> Res<Said> {
    let unreadable = || "The tutor's answer could not be read. Ask again.".to_owned();
    let value: Value = serde_json::from_str(answer.trim()).map_err(|_| unreadable())?;
    if let Some(name) = value.get("tool").and_then(Value::as_str) {
        let tool = Tool::from_name(name.trim()).ok_or_else(unreadable)?;
        let what = match text_of(&value, "what") {
            what if what.is_empty() => text_of(&value, "about"),
            what => what,
        };
        return Ok(Said::Tool {
            tool,
            lesson: text_of(&value, "lesson"),
            what,
        });
    }
    let say = text_of(&value, "say");
    if say.is_empty() {
        return Err(unreadable());
    }
    let sources = value
        .get("sources")
        .and_then(Value::as_array)
        .map(|ids| {
            ids.iter()
                .filter_map(Value::as_str)
                .map(|id| id.trim().to_owned())
                .collect()
        })
        .unwrap_or_default();
    Ok(Said::Words {
        say,
        sources,
        verdict: Verdict::from_name(&text_of(&value, "verdict")),
    })
}

/// The lesson step a pointer names: the text just before `step`, or the
/// step itself.
fn taught_at(lesson: &Lesson, step: usize) -> u32 {
    let at = lesson.steps[..=step.min(lesson.steps.len().saturating_sub(1))]
        .iter()
        .rposition(|s| matches!(s, Step::Text { .. }))
        .unwrap_or(step);
    count(at)
}

fn source(lesson: &Lesson, step: Option<u32>) -> Source {
    Source {
        lesson: lesson.id.clone(),
        lesson_title: lesson.title.clone(),
        step,
    }
}

/// Where the lessons teach what `place` needs: chosen here, not by the
/// model.
fn pointers(place: &Place) -> Vec<Source> {
    match place {
        Place::Lesson { lesson, step } => vec![source(lesson, Some(taught_at(lesson, *step)))],
        Place::Build { .. } => place
            .lessons()
            .iter()
            .take(3)
            .filter_map(|id| learn_content::lesson(id))
            .map(|lesson| source(&lesson, None))
            .collect(),
    }
}

/// The modes offered at a spot: a build has no Explain (hints only).
pub fn modes(on_build: bool) -> Vec<Mode> {
    Mode::ALL
        .into_iter()
        .filter(|m| !(on_build && *m == Mode::Explain))
        .collect()
}

/// The fact-checked questions a mistake at `place` brings back: the
/// question at the step (or the nearest one before it, else after it);
/// for a build, the questions of the lessons its test leans on that the
/// owner has begun, those missed before first.
fn questions_for(place: &Place, seen: &Seen) -> Vec<String> {
    match place {
        Place::Lesson { lesson, step } => {
            let question = |s: &Step| match s {
                Step::Question(q) => Some(q.id.clone()),
                _ => None,
            };
            lesson.steps[..=*step]
                .iter()
                .rev()
                .find_map(question)
                .or_else(|| lesson.steps[*step..].iter().find_map(question))
                .into_iter()
                .collect()
        }
        Place::Build { .. } => {
            let missed: BTreeSet<&str> = seen
                .answers
                .iter()
                .filter(|a| !a.correct)
                .map(|a| a.question.as_str())
                .collect();
            let mut out = Vec::new();
            for id in place.lessons() {
                if seen.lessons.get(&id).is_none_or(|p| p.reached == 0) {
                    continue;
                }
                let Some(lesson) = learn_content::lesson(&id) else {
                    continue;
                };
                let mut ids: Vec<&str> = lesson.questions().map(|q| q.id.as_str()).collect();
                ids.sort_by_key(|q| !missed.contains(q));
                out.extend(ids.into_iter().take(2).map(str::to_owned));
            }
            out.truncate(MAX_REQUEUED);
            out
        }
    }
}

impl Service {
    /// Everything the rules look at, as saved on `today`.
    fn seen(conn: &Connection, today: &str) -> Res<Seen> {
        day(today)?;
        let mut seen = Seen {
            today: today.to_owned(),
            ..Seen::default()
        };
        {
            let mut stmt = db(conn
                .prepare("SELECT lesson, reached, done_at IS NOT NULL, updated_at FROM lessons"))?;
            let rows = db(stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    Progress {
                        reached: r.get(1)?,
                        done: r.get(2)?,
                        updated: r.get(3)?,
                    },
                ))
            }))?;
            seen.lessons = db(rows.collect())?;
        }
        {
            let mut stmt =
                db(conn.prepare("SELECT question, at, correct FROM answers ORDER BY at, id"))?;
            let rows = db(stmt.query_map([], |r| {
                Ok(Answered {
                    question: r.get(0)?,
                    at: r.get(1)?,
                    correct: r.get(2)?,
                })
            }))?;
            seen.answers = db(rows.collect())?;
        }
        {
            let mut stmt = db(conn.prepare(
                "SELECT question, due FROM reviews WHERE due <= ?1 ORDER BY due, question",
            ))?;
            let rows = db(stmt.query_map([today], |r| Ok((r.get(0)?, r.get(1)?))))?;
            let due: Vec<(String, String)> = db(rows.collect())?;
            // A question a later edit removed is no longer asked.
            let mut known: BTreeMap<String, bool> = BTreeMap::new();
            seen.due = due
                .into_iter()
                .filter(|(id, _)| {
                    *known.entry(id.clone()).or_insert_with(|| {
                        learn_content::lesson(lesson_of(id))
                            .is_some_and(|l| l.questions().any(|q| q.id == *id))
                    })
                })
                .collect();
        }
        for (build, ticked) in Self::ticked(conn)? {
            seen.ticked.insert(build, ticked.into_keys().collect());
        }
        {
            let mut stmt =
                db(conn.prepare("SELECT at, spot, kind FROM tutor_notes ORDER BY at, id"))?;
            let rows = db(stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            }))?;
            for row in rows {
                let (at, spot, kind) = db(row)?;
                if let (Some(spot), Some(kind)) =
                    (Spot::from_key(&spot), NoteKind::from_name(&kind))
                {
                    seen.notes.push(Note { at, spot, kind });
                }
            }
        }
        {
            let mut stmt = db(conn.prepare("SELECT lesson, decision, at FROM tutor_gaps"))?;
            let rows = db(stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            }))?;
            for row in rows {
                let (lesson, decision, at) = db(row)?;
                seen.decisions
                    .insert(lesson, (Decision::from_name(&decision), at));
            }
        }
        Ok(seen)
    }

    /// What to do now, in order, by the rules of [`rules`].
    pub fn route(&self, today: &str) -> Res<Route> {
        Ok(rules::route(&Self::seen(&self.conn(), today)?))
    }

    /// What the owner has not got hold of yet, each with what shows it.
    pub fn gaps(&self, today: &str) -> Res<Vec<Gap>> {
        Ok(rules::gaps(&Self::seen(&self.conn(), today)?))
    }

    /// The owner's decision about the gap of `lesson`. Nothing is written
    /// into the course: an accepted "lesson worth writing" is a wish.
    pub fn decide_gap(&self, lesson: &str, decision: Decision, today: &str) -> Res<()> {
        day(today)?;
        learn_content::lesson(lesson).ok_or("That lesson does not exist.")?;
        let conn = self.conn();
        if decision == Decision::Open {
            db(conn.execute("DELETE FROM tutor_gaps WHERE lesson = ?1", [lesson]))?;
        } else {
            db(conn.execute(
                "INSERT INTO tutor_gaps (lesson, decision, at) VALUES (?1, ?2, ?3)
                 ON CONFLICT (lesson) DO UPDATE SET decision = ?2, at = ?3",
                params![lesson, decision.name(), today],
            ))?;
        }
        Ok(())
    }

    fn options_in(conn: &Connection) -> Res<Options> {
        let saved: Option<String> = db(conn
            .query_row(
                "SELECT value FROM tutor_options WHERE name = 'options'",
                [],
                |r| r.get(0),
            )
            .optional())?;
        // Options saved by an older version read as the defaults.
        Ok(saved
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_default())
    }

    /// The tutor's options.
    pub fn tutor_options(&self) -> Res<Options> {
        Self::options_in(&self.conn())
    }

    pub fn save_tutor_options(&self, options: Options) -> Res<Options> {
        let json = serde_json::to_string(&options).map_err(|e| e.to_string())?;
        db(self.conn().execute(
            "INSERT INTO tutor_options (name, value) VALUES ('options', ?1)
             ON CONFLICT (name) DO UPDATE SET value = ?1",
            [json],
        ))?;
        Ok(options)
    }

    fn rung_in(conn: &Connection, spot: &Spot) -> Res<Option<Rung>> {
        let rung: Option<u8> = db(conn
            .query_row(
                "SELECT rung FROM tutor_ladder WHERE spot = ?1",
                [spot.key()],
                |r| r.get(0),
            )
            .optional())?;
        Ok(rung.and_then(Rung::from_number))
    }

    /// Whether the last rung was reached at `spot` before.
    fn topped_in(conn: &Connection, spot: &Spot) -> Res<bool> {
        db(conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM tutor_notes WHERE spot = ?1 AND kind = ?2)",
            params![spot.key(), NoteKind::Ladder.name()],
            |r| r.get(0),
        ))
    }

    fn log_in(conn: &Connection, spot: &Spot) -> Res<Vec<Exchange>> {
        let mut stmt =
            db(conn.prepare("SELECT at, asked, reply FROM tutor_log WHERE spot = ?1 ORDER BY id"))?;
        let rows = db(stmt.query_map([spot.key()], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        }))?;
        let mut out = Vec::new();
        for row in rows {
            let (at, asked, reply) = db(row)?;
            if let Ok(reply) = serde_json::from_str(&reply) {
                out.push(Exchange { at, asked, reply });
            }
        }
        Ok(out)
    }

    /// What the tutor's panel shows at `spot`.
    pub fn tutor_panel(&self, spot: &Spot, tools: &dyn Tools) -> Res<Panel> {
        let place = Place::find(spot)?;
        let conn = self.conn();
        Ok(Panel {
            options: Self::options_in(&conn)?,
            tools: tools::states(tools),
            modes: modes(place.is_build()),
            predict: place.is_run(),
            rung: Self::rung_in(&conn, spot)?,
            log: Self::log_in(&conn, spot)?,
        })
    }

    /// Start the hint ladder at `spot` from the bottom again, and clear
    /// what was said there.
    pub fn tutor_reset(&self, spot: &Spot) -> Res<()> {
        let conn = self.conn();
        db(conn.execute("DELETE FROM tutor_ladder WHERE spot = ?1", [spot.key()]))?;
        db(conn.execute("DELETE FROM tutor_log WHERE spot = ?1", [spot.key()]))?;
        Ok(())
    }

    /// Bring `questions` back for review tomorrow, from the first rung.
    /// One that is due sooner stays where it is.
    fn requeue(conn: &Connection, questions: &[String], today: &str) -> Res<()> {
        let tomorrow = day(today)?.saturating_add(1.days()).to_string();
        for question in questions {
            db(conn.execute(
                "INSERT INTO reviews (question, due, rung, seen) VALUES (?1, ?2, 0, '')
                 ON CONFLICT (question) DO UPDATE SET due = MIN(due, ?2), rung = 0",
                params![question, tomorrow],
            ))?;
        }
        Ok(())
    }

    /// Keep an exchange, and what follows from it.
    fn keep(
        conn: &Connection,
        spot: &Spot,
        asked: &str,
        reply: &Reply,
        note: Option<NoteKind>,
        today: &str,
    ) -> Res<()> {
        let key = spot.key();
        // All of it or none of it: a rung is not taken without its exchange.
        let conn = db(conn.unchecked_transaction())?;
        if let Some(rung) = reply.rung {
            db(conn.execute(
                "INSERT INTO tutor_ladder (spot, rung, at) VALUES (?1, ?2, ?3)
                 ON CONFLICT (spot) DO UPDATE SET rung = ?2, at = ?3",
                params![key, rung.number(), today],
            ))?;
        }
        match note {
            // The last rung is a mistake once at a spot, whoever asks twice.
            Some(NoteKind::Ladder) => {
                db(conn.execute(
                    "INSERT INTO tutor_notes (at, spot, kind) SELECT ?1, ?2, ?3
                     WHERE NOT EXISTS
                     (SELECT 1 FROM tutor_notes WHERE spot = ?2 AND kind = ?3)",
                    params![today, key, NoteKind::Ladder.name()],
                ))?;
            }
            Some(kind) => {
                db(conn.execute(
                    "INSERT INTO tutor_notes (at, spot, kind) VALUES (?1, ?2, ?3)",
                    params![today, key, kind.name()],
                ))?;
            }
            None => {}
        }
        Self::requeue(&conn, &reply.requeued, today)?;
        let json = serde_json::to_string(reply).map_err(|e| e.to_string())?;
        db(conn.execute(
            "INSERT INTO tutor_log (spot, at, asked, reply) VALUES (?1, ?2, ?3, ?4)",
            params![key, today, context::shortened(asked, MAX_ASKED), json],
        ))?;
        db(conn.execute(
            "DELETE FROM tutor_log WHERE spot = ?1 AND id NOT IN
             (SELECT id FROM tutor_log WHERE spot = ?1 ORDER BY id DESC LIMIT ?2)",
            params![key, LOG_KEPT],
        ))?;
        db(conn.commit())
    }

    /// Ask the tutor. The model writes the words; everything else about
    /// the answer is decided here (see the module's text).
    pub fn ask_tutor(
        &self,
        ask: &Ask,
        today: &str,
        model: &dyn Model,
        tools: &dyn Tools,
    ) -> Res<Reply> {
        day(today)?;
        let place = Place::find(&ask.spot)?;
        let on_build = place.is_build();
        if !modes(on_build).contains(&ask.mode) {
            return Err(
                "On a build the tutor gives hints and checks your reasoning. It does not explain the solution."
                    .to_owned(),
            );
        }
        if ask.text.chars().count() > MAX_ASKED || ask.prediction.chars().count() > MAX_ASKED {
            return Err(format!(
                "That is too long for the tutor ({MAX_ASKED} characters at most). Cut it down to the part you are unsure of."
            ));
        }
        let (text, prediction) = (ask.text.trim(), ask.prediction.trim());
        let asked = if prediction.is_empty() {
            text.to_owned()
        } else {
            format!("I predict: {prediction}\n\n{text}")
        };
        // What the rules look at, read before the model is asked: the
        // data is not held while it answers.
        let (seen, options, last_rung, log, topped) = {
            let conn = self.conn();
            (
                Self::seen(&conn, today)?,
                Self::options_in(&conn)?,
                Self::rung_in(&conn, &ask.spot)?,
                Self::log_in(&conn, &ask.spot)?,
                Self::topped_in(&conn, &ask.spot)?,
            )
        };

        // Explain it back: the tutor's last words here asked for it.
        let explaining_back = ask.mode == Mode::Check
            && log
                .last()
                .is_some_and(|e| e.reply.wants == Wants::ExplainBack);
        if ask.mode == Mode::Check {
            // Predict before run: where something is run, a check starts
            // with what the owner expects. These words are the app's own.
            // (Saying the tutor's last words back is not a run.)
            if place.is_run() && prediction.is_empty() && !explaining_back {
                let reply = Reply {
                    mode: Mode::Check,
                    text: "Before you run it, or tell me what it did: **what do you expect to happen, and why?** Write your prediction first. Being wrong about it is the useful part.".to_owned(),
                    ran_nothing: true,
                    wants: Wants::Prediction,
                    ..Reply::default()
                };
                Self::keep(&self.conn(), &ask.spot, &asked, &reply, None, today)?;
                return Ok(reply);
            }
            if text.is_empty() {
                return Err(if place.is_run() {
                    "Now write what happened when you ran it, or your reasoning: the tutor checks it against your prediction.".to_owned()
                } else {
                    "Write it in your own words first: the tutor checks what you wrote.".to_owned()
                });
            }
        }

        let (rung, more_hints) = match ask.mode {
            Mode::Hint => {
                let (rung, more) = ladder::climb(last_rung, options.top_rung);
                (Some(rung), more)
            }
            _ => (None, false),
        };
        let states = tools::states(tools);
        let system = context::system(ask.mode, rung, &place, &states);
        let mut prompt = context::prompt(
            &place,
            ask.mode,
            rung,
            &seen,
            &log,
            &Asked { text, prediction },
        );
        if explaining_back {
            prompt.push_str("The learner is saying your last words at this spot back in their own words. Judge whether they have the idea, not whether they repeat you.\n");
        }
        // A lookup made for a hint's first rungs leaves the answers out.
        let answers = rung.is_none_or(ladder::knows_answer);
        let hints_only = filter::hints_only(ask.mode, on_build);

        let mut runs: Vec<ToolRun> = Vec::new();
        let mut words = None;
        // An answer sent back for holding code, kept in case no other comes.
        let mut held = None;
        for _ in 0..MAX_TURNS {
            match parse(&model.ask(&system, &prompt)?)? {
                Said::Tool { tool, lesson, what } => {
                    let run = if tool == Tool::LookupLesson {
                        tools::lookup_lesson(&lesson, &what, answers)
                    } else if what.contains(".reference") {
                        // The reference solutions are nobody's to run or read here.
                        ToolRun {
                            tool,
                            asked: String::new(),
                            ran: false,
                            passed: false,
                            output: "The reference solutions are not the tutor's to use."
                                .to_owned(),
                        }
                    } else {
                        let mut run = tools.run(tool, &ask.spot, &what);
                        run.tool = tool;
                        run.output = context::without_reference(&run.output);
                        run
                    };
                    let output = context::shortened(&run.output, MAX_TOOL_PROMPT);
                    prompt.push_str(&format!(
                        "\nResult of {} ({}): {}\n",
                        run.tool.name(),
                        run.asked,
                        if run.tool.runs_code() && !run.ran {
                            format!("{output} Nothing was run.")
                        } else {
                            output
                        }
                    ));
                    runs.push(run);
                }
                Said::Words {
                    say,
                    sources,
                    verdict,
                } => {
                    // Too much code for this place: asked once more, in words.
                    if !filter::passes(&say, hints_only) && held.is_none() {
                        held = Some((say, sources, verdict));
                        prompt.push_str(if hints_only {
                            "\nYour last answer held code. That is not allowed here. Answer again in words only: no code block, no line of code.\n"
                        } else {
                            "\nYour last answer held too much code. Answer again in words, with a few lines of code at most.\n"
                        });
                        continue;
                    }
                    words = Some((say, sources, verdict));
                    break;
                }
            }
        }
        // Sent back on the last turn: what it said then is judged, and withheld.
        let Some((say, named, verdict)) = words.or(held) else {
            return Err(
                "The tutor kept asking for tools and gave no answer. Ask again.".to_owned(),
            );
        };

        let withheld = !filter::passes(&say, hints_only);
        let ran_nothing = !runs.iter().any(|r| r.tool.runs_code() && r.ran);
        let failed = runs
            .iter()
            .any(|r| r.tool.runs_code() && r.ran && !r.passed);
        // The verdict on the owner's words stands even when the tutor's
        // own words are withheld.
        let verdict = match ask.mode {
            Mode::Check => verdict,
            _ => Verdict::None,
        };
        let mut said = if withheld {
            filter::WITHHELD.to_owned()
        } else {
            say
        };
        // A judgement of the owner's code that no run stands behind says so.
        let about_code = on_build || filter::holds_code(text);
        if !withheld {
            let judged = about_code || (verdict.is_mistake() && place.is_run());
            if ran_nothing && (judged || filter::claims_fault(&said, about_code)) {
                said.push_str("\n\n");
                said.push_str(filter::RAN_NOTHING);
            } else if !ran_nothing && !failed && filter::claims_fault(&said, about_code) {
                // What ran passed: it does not show the fault spoken of.
                said.push_str("\n\n");
                said.push_str(filter::NO_FAULT_SHOWN);
            }
        }
        // A withheld hint takes no rung: the next one is asked at the same.
        let (rung_taken, more_hints) = if withheld && rung.is_some() {
            (None, true)
        } else {
            (rung, more_hints)
        };

        // Where the lessons teach it: the pointer rung's are chosen here;
        // the model's own are kept only when they are real lessons.
        let mut sources = if rung == Some(Rung::Pointer) {
            pointers(&place)
        } else {
            Vec::new()
        };
        for id in named {
            if sources.iter().any(|s| s.lesson == id) {
                continue;
            }
            if let Some(lesson) = learn_content::lesson(&id) {
                sources.push(source(&lesson, None));
            }
        }
        sources.truncate(4);

        // A mistake made with the tutor: an explanation judged wrong, or
        // a hint asked up to the last rung for the first time.
        let note = if verdict.is_mistake() {
            Some(NoteKind::Check)
        } else if rung_taken == Some(Rung::Name) && !topped {
            Some(NoteKind::Ladder)
        } else {
            None
        };
        let requeued = if note.is_some() {
            questions_for(&place, &seen)
        } else {
            Vec::new()
        };
        let wants = match ask.mode {
            Mode::Explain if !withheld => Wants::ExplainBack,
            Mode::Hint if !more_hints && !withheld => Wants::ExplainBack,
            _ => Wants::Nothing,
        };
        for run in &mut runs {
            run.output = context::shortened(&run.output, MAX_TOOL_OUTPUT);
        }
        let reply = Reply {
            mode: ask.mode,
            text: said,
            rung: rung_taken,
            more_hints,
            sources,
            tools: runs,
            ran_nothing,
            withheld,
            verdict,
            wants,
            requeued,
            model: model.name(),
        };
        Self::keep(&self.conn(), &ask.spot, &asked, &reply, note, today)?;
        Ok(reply)
    }

    /// The route in the tutor's words. The model may only say why; the
    /// items and their order are the rules'.
    pub fn route_in_words(&self, today: &str, model: &dyn Model) -> Res<Reply> {
        let route = self.route(today)?;
        if route.items.is_empty() {
            return Err("There is nothing on the route to explain.".to_owned());
        }
        let mut prompt = String::from(
            "This is the learner's route for today, worked out by fixed rules from their saved progress. Each line has the rule's reason and what it saw.\n",
        );
        for (at, item) in route.items.iter().enumerate() {
            prompt.push_str(&format!(
                "{}. {}: {}. Reason: {} Seen: {}.\n",
                at + 1,
                match item.what {
                    learn_types::tutor::Move::Review => "Review",
                    learn_types::tutor::Move::Back => "Go back to the lesson",
                    learn_types::tutor::Move::Next => "Lesson",
                    learn_types::tutor::Move::Build => "Build",
                },
                item.title,
                item.why,
                item.evidence.join("; ")
            ));
        }
        let system = "You are the tutor inside a learning app for one learner. Put the route below into plain, encouraging words for the learner: why this order makes sense, in at most 120 words. You may NOT add, remove, reorder or change any item, and you may not state any fact that is not in the route. Answer with ONE JSON object: {\"say\": \"<your words>\"}";
        let Said::Words { say, .. } = parse(&model.ask(system, &prompt)?)? else {
            return Err("The tutor's answer could not be read. Ask again.".to_owned());
        };
        Ok(Reply {
            mode: Mode::Explain,
            text: say,
            ran_nothing: true,
            model: model.name(),
            ..Reply::default()
        })
    }
}

/// The model the owner chose, when it is not Mistral (whose client the
/// server builds, with the key from Settings).
pub fn slot(provider: Provider) -> Option<Box<dyn Model>> {
    match provider {
        Provider::Mistral => None,
        Provider::Gemini => Some(Box::new(Gemini)),
    }
}

#[cfg(test)]
mod tests;
