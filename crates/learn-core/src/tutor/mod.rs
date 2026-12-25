//! The tutor: two jobs done by rules ([`rules`]: the route, and the gaps
//! with what shows them), and a live helper in three modes (explain,
//! hint, check) that points back into the fixed lessons.
//!
//! What is decided in code and not by the model: the route and the gaps;
//! the rung of a hint ([`ladder`]); what a hint may hold ([`filter`]);
//! what the model is told ([`context`], rebuilt from Learn's data on each
//! call); which tools exist here ([`tools`]); that a check starts with a
//! prediction; that a judgement of code no tool ran says so; and which
//! fact-checked questions a mistake brings back for review. Practice
//! questions the model writes for a gap ([`practice`]) are offered by the
//! rules, checked in code before they are shown, and change nothing the
//! rules look at.
//!
//! The model is behind [`Model`]: the server gives a Mistral one, and
//! [`Gemini`] keeps the second place until there is a key for it.

pub mod context;
pub mod filter;
pub mod ladder;
pub mod practice;
pub mod rules;
pub mod tools;

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use jiff::ToSpan;
use learn_types::tutor::{
    Ask, Decision, Exchange, Gap, Mode, Options, Panel, Provider, Reply, Route, Rung, Source, Spot,
    Tool, ToolRun, Verdict, Wants,
};
use learn_types::{Answer, Build, Lesson, Step, plain};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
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
CREATE TABLE IF NOT EXISTS tutor_given (
    spot TEXT PRIMARY KEY,
    lines INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS tutor_practice (
    lesson TEXT PRIMARY KEY,
    at TEXT NOT NULL,
    model TEXT NOT NULL,
    dropped INTEGER NOT NULL,
    questions TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS tutor_log_spot ON tutor_log (spot, id);
CREATE INDEX IF NOT EXISTS tutor_notes_spot ON tutor_notes (spot, kind);
";

/// Times the model is asked for one answer, tool requests included.
const MAX_TURNS: usize = 4;
/// Exchanges kept for one spot.
const LOG_KEPT: i64 = 30;
/// Notes of one kind kept for one spot (one a day at most).
const NOTES_KEPT: i64 = 30;
/// How long one question to the tutor may take, every turn included.
/// The tunnel in front of the server gives up near 100 seconds, and one
/// turn on the server's client takes 30 at most.
pub const ASK_DEADLINE: Duration = Duration::from_secs(60);
/// Said when the deadline passes: nothing is kept and no rung is taken.
pub const TOO_LONG: &str = "The tutor took too long to answer, so nothing was kept. Ask again.";
/// Added to why no answer came when a check ran for it all the same.
pub const RUN_KEPT: &str = "The check that ran is kept with the tutor's answers here. Ask again.";
/// Said when the model's answer is not the JSON asked for.
pub const UNREADABLE: &str = "The tutor's answer could not be read. Ask again.";
/// Said when a hint is asked for after the last rung the owner allows.
pub const LADDER_DONE: &str = "That was the last hint here. Say the idea back in your own words with Check, or start the hints again.";
/// Said about a lesson step the owner has not reached.
pub const NOT_REACHED: &str =
    "The tutor answers about the steps you have reached. Go on in the lesson first.";
/// Questions one mistake brings back for review, at most.
const MAX_REQUEUED: usize = 4;
/// Characters of a tool's output the model is given.
const MAX_TOOL_PROMPT: usize = 2_000;
/// Characters of a tool's output kept in a reply.
const MAX_TOOL_OUTPUT: usize = 600;

/// A model that answers one prompt with a JSON object. Which one is the
/// owner's choice ([`Provider`], made in Settings); the tutor's rules do
/// not depend on it.
///
/// It is not `this_is_giedrius_core::ai::Generate`, which the finance
/// app's models implement: learn-core does not depend on the finance core
/// (a whole ledger service for one trait), and `Generate`'s error drops
/// the short reason the owner is shown here. The server's Mistral tutor
/// wraps the same client.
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
pub const NO_GEMINI: &str = "Gemini has no key yet, so it cannot answer. Choose Mistral for the tutor in Settings → General → AI.";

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
    let unreadable = || UNREADABLE.to_owned();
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

/// Why the model's answer may not be shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Refused {
    /// More code than may be given here, in it or at this spot all told.
    Code,
    /// A build's name below the last rung, or the question's answer in a
    /// lesson's hint.
    GaveAway,
    /// It claims to have run something, and nothing ran.
    ClaimedRun,
}

impl Refused {
    /// What the model is told when it is asked once more.
    fn again(self, hints_only: bool) -> &'static str {
        match self {
            Self::Code if hints_only => {
                "\nYour last answer held code. That is not allowed here. Answer again in words only: no code block, no line of code.\n"
            }
            Self::Code => {
                "\nYour last answer held too much code. Answer again in words, with a few lines of code at most.\n"
            }
            Self::GaveAway => {
                "\nYour last answer gave away more than this hint may: it named the function or gave the answer. Answer again without either.\n"
            }
            Self::ClaimedRun => {
                "\nYour last answer claimed you ran, compiled or tested something. You cannot run anything, and nothing was run. Answer again without that claim.\n"
            }
        }
    }

    /// What the owner is shown in its place.
    fn shown(self) -> &'static str {
        match self {
            Self::Code => filter::WITHHELD,
            Self::GaveAway => filter::GAVE_AWAY,
            Self::ClaimedRun => filter::CLAIMED_RUN,
        }
    }
}

/// The names a build's brief and milestones give in backticks: what its
/// owner is to write (`decode`, `step`, `Cpu`). A hint below the last
/// rung may not name them.
fn build_names(build: &Build) -> Vec<String> {
    let mut names: BTreeSet<String> = BTreeSet::new();
    let texts = std::iter::once(build.brief.as_str())
        .chain(build.milestones.iter().map(|m| m.body.as_str()));
    for text in texts {
        for piece in filter::inline_names(text) {
            let piece = piece.trim_end_matches("()");
            let identifier = piece.chars().count() >= 2
                && piece.starts_with(|c: char| c.is_alphabetic() || c == '_')
                && piece
                    .chars()
                    .all(|c| c.is_alphanumeric() || c == '_' || c == ':');
            if identifier {
                names.insert(piece.to_owned());
            }
        }
    }
    names.into_iter().collect()
}

/// The fact-checked questions a mistake at `place` brings back: the
/// question at the step, or the nearest one before it (never one after
/// it: the owner has not seen that one); for a build, the questions of
/// the lessons its test leans on that the owner has begun, those missed
/// before first.
fn questions_for(place: &Place, seen: &Seen) -> Vec<String> {
    match place {
        Place::Lesson { lesson, step } => lesson.steps[..=*step]
            .iter()
            .rev()
            .find_map(|s| match s {
                Step::Question(q) => Some(q.id.clone()),
                _ => None,
            })
            .into_iter()
            .collect(),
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

/// Practice was held off until the owner decided, so options saved
/// before then say it is off whatever the owner wanted. Once, when the
/// file is opened, they are turned on; a choice saved since stands.
/// Looked at and done in one immediate transaction: a second process
/// opening the file at the same time waits, then finds the marker.
pub(crate) fn practice_decided(conn: &Connection) -> Res<()> {
    let conn = db(Transaction::new_unchecked(
        conn,
        TransactionBehavior::Immediate,
    ))?;
    let done: bool = db(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM tutor_options WHERE name = 'practice')",
        [],
        |r| r.get(0),
    ))?;
    if done {
        return Ok(());
    }
    let saved: Option<String> = db(conn
        .query_row(
            "SELECT value FROM tutor_options WHERE name = 'options'",
            [],
            |r| r.get(0),
        )
        .optional())?;
    if let Some(options) = saved.and_then(|json| serde_json::from_str::<Options>(&json).ok()) {
        let options = Options {
            generate_reviews: true,
            ..options
        };
        let json = serde_json::to_string(&options).map_err(|e| e.to_string())?;
        db(conn.execute(
            "UPDATE tutor_options SET value = ?1 WHERE name = 'options'",
            [json],
        ))?;
    }
    db(conn.execute(
        "INSERT OR IGNORE INTO tutor_options (name, value) VALUES ('practice', 'decided')",
        [],
    ))?;
    db(conn.commit())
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
    /// Practice is offered for a gap as the rules say, while the owner's
    /// option is on.
    pub fn gaps(&self, today: &str) -> Res<Vec<Gap>> {
        let conn = self.conn();
        let on = Self::options_in(&conn)?.generate_reviews;
        let mut gaps = rules::gaps(&Self::seen(&conn, today)?);
        for gap in &mut gaps {
            gap.practice &= on;
        }
        Ok(gaps)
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
        // Options that cannot be read read as the defaults.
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
            builds_folder: tools.folder(),
        })
    }

    /// The folder that holds the owner's builds, as the owner set it for
    /// the tools that run code on the laptop; empty until then. Kept with
    /// the tutor's options, apart from them: only the desktop app uses it.
    pub fn builds_folder(&self) -> Res<String> {
        let saved: Option<String> = db(self
            .conn()
            .query_row(
                "SELECT value FROM tutor_options WHERE name = 'builds_folder'",
                [],
                |r| r.get(0),
            )
            .optional())?;
        Ok(saved.unwrap_or_default())
    }

    /// Keep `folder` as the builds folder (empty: unset). Whether it is a
    /// folder that may be used is the caller's to check.
    pub fn save_builds_folder(&self, folder: &str) -> Res<String> {
        db(self.conn().execute(
            "INSERT INTO tutor_options (name, value) VALUES ('builds_folder', ?1)
             ON CONFLICT (name) DO UPDATE SET value = ?1",
            [folder],
        ))?;
        Ok(folder.to_owned())
    }

    /// Lines of code the hints at `spot` have held, all told.
    fn given_in(conn: &Connection, spot: &Spot) -> Res<usize> {
        let lines: Option<i64> = db(conn
            .query_row(
                "SELECT lines FROM tutor_given WHERE spot = ?1",
                [spot.key()],
                |r| r.get(0),
            )
            .optional())?;
        Ok(lines.map_or(0, |n| usize::try_from(n).unwrap_or(usize::MAX)))
    }

    /// Start the hint ladder at `spot` from the bottom again, and clear
    /// what was said there. The tally of code the hints there held is
    /// kept: starting again does not make room for more.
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
        given: usize,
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
        if given > 0 {
            db(conn.execute(
                "INSERT INTO tutor_given (spot, lines) VALUES (?1, ?2)
                 ON CONFLICT (spot) DO UPDATE SET lines = lines + ?2",
                params![key, i64::try_from(given).unwrap_or(i64::MAX)],
            ))?;
        }
        if let Some(kind) = note {
            // The last rung is a mistake once at a spot, whoever asks
            // twice; a check judged wrong is one a day there, however
            // often it is asked.
            let same_day = if kind == NoteKind::Ladder {
                ""
            } else {
                " AND at = ?1"
            };
            db(conn.execute(
                &format!(
                    "INSERT INTO tutor_notes (at, spot, kind) SELECT ?1, ?2, ?3
                     WHERE NOT EXISTS
                     (SELECT 1 FROM tutor_notes WHERE spot = ?2 AND kind = ?3{same_day})"
                ),
                params![today, key, kind.name()],
            ))?;
            db(conn.execute(
                "DELETE FROM tutor_notes WHERE spot = ?1 AND kind = ?2 AND id NOT IN
                 (SELECT id FROM tutor_notes WHERE spot = ?1 AND kind = ?2
                  ORDER BY id DESC LIMIT ?3)",
                params![key, kind.name(), NOTES_KEPT],
            ))?;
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
    /// the answer is decided here (see the module's text). It answers
    /// within [`ASK_DEADLINE`], or keeps nothing.
    pub fn ask_tutor(
        &self,
        ask: &Ask,
        today: &str,
        model: &dyn Model,
        tools: &dyn Tools,
    ) -> Res<Reply> {
        self.ask_tutor_by(ask, today, model, tools, Instant::now() + ASK_DEADLINE)
    }

    /// [`Self::ask_tutor`], answered by `deadline`: past it, the answer
    /// is dropped, nothing is kept and no rung is taken.
    pub fn ask_tutor_by(
        &self,
        ask: &Ask,
        today: &str,
        model: &dyn Model,
        tools: &dyn Tools,
        deadline: Instant,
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
        let (seen, options, last_rung, log, topped, given) = {
            let conn = self.conn();
            (
                Self::seen(&conn, today)?,
                Self::options_in(&conn)?,
                Self::rung_in(&conn, &ask.spot)?,
                Self::log_in(&conn, &ask.spot)?,
                Self::topped_in(&conn, &ask.spot)?,
                Self::given_in(&conn, &ask.spot)?,
            )
        };
        // A step the owner has not reached is not asked about: its
        // question's answer is told to an explanation or a check.
        if let Place::Lesson { lesson, step } = &place {
            let progress = seen.lessons.get(&lesson.id);
            let reached = progress.map_or(0, |p| p.reached as usize);
            if !progress.is_some_and(|p| p.done) && *step > reached {
                return Err(NOT_REACHED.to_owned());
            }
        }
        // After the last rung the owner allows, no more hints here until
        // the ladder starts again.
        if ask.mode == Mode::Hint && last_rung.is_some_and(|r| r >= options.top_rung) {
            return Err(LADDER_DONE.to_owned());
        }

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
                Self::keep(&self.conn(), &ask.spot, &asked, &reply, None, 0, today)?;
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
        prompt.push_str(&self.can_do_line());
        if explaining_back {
            prompt.push_str("The learner is saying your last words at this spot back in their own words. Judge whether they have the idea, not whether they repeat you.\n");
        }
        // A lookup made for a hint's first rungs leaves the answers out.
        let answers = rung.is_none_or(ladder::knows_answer);
        let room = filter::Room::of(ask.mode, on_build);
        let hints_only = filter::hints_only(ask.mode, on_build);
        // What a hint below the last rung may not name: the build's own
        // names. What a hint in a lesson may not say: the question's answer.
        let off_limits: Vec<String> = match (&place, rung) {
            (Place::Build { build, .. }, Some(rung)) if rung < Rung::Name => build_names(build),
            _ => Vec::new(),
        };
        let answer: Vec<String> = match &place {
            Place::Lesson { lesson, step } if ask.mode == Mode::Hint => {
                match &lesson.steps[*step] {
                    // A figure is given away without its unit too.
                    Step::Question(q) => match &q.answer {
                        Answer::Number { value, .. } => vec![plain(*value), q.answer.shown()],
                        other => vec![other.shown()],
                    },
                    _ => Vec::new(),
                }
            }
            _ => Vec::new(),
        };
        // Why an answer may not be shown, if it may not.
        let refused = |say: &str, ran: bool| {
            let lines = filter::code(say).lines();
            if !filter::passes(say, room) || (hints_only && given + lines > filter::SPOT_LINES) {
                Some(Refused::Code)
            } else if filter::inline_names(say)
                .iter()
                .any(|piece| off_limits.iter().any(|name| filter::names(piece, name)))
                || answer.iter().any(|shown| filter::gives(say, shown))
            {
                Some(Refused::GaveAway)
            } else if !ran && filter::claims_run(say) {
                Some(Refused::ClaimedRun)
            } else {
                None
            }
        };
        let ran_code = |runs: &[ToolRun]| runs.iter().any(|r| r.tool.runs_code() && r.ran);

        let mut runs: Vec<ToolRun> = Vec::new();
        let mut words = None;
        // An answer sent back, kept in case no other comes.
        let mut held = None;
        // Why no answer came, once something was asked of the model.
        let mut failed_turn = None;
        for _ in 0..MAX_TURNS {
            if Instant::now() >= deadline {
                failed_turn = Some(TOO_LONG.to_owned());
                break;
            }
            let asked_at = Instant::now();
            let said = model.ask(&system, &prompt).and_then(|a| {
                if Instant::now() >= deadline {
                    Err(TOO_LONG.to_owned())
                } else {
                    parse(&a)
                }
            });
            // The last turn's length: what the turn after a run may take.
            let turn = asked_at.elapsed();
            let said = match said {
                Ok(said) => said,
                Err(why) => {
                    failed_turn = Some(why);
                    break;
                }
            };
            match said {
                Said::Tool { tool, lesson, what } => {
                    let left = deadline.saturating_duration_since(Instant::now());
                    let run = if tool == Tool::LookupLesson {
                        tools::lookup_lesson(&lesson, &what, answers)
                    } else if tool.runs_code()
                        && tools.limit() > Duration::ZERO
                        && left < tools.limit() + turn
                    {
                        // A run the answer could not wait for is not started.
                        ToolRun {
                            tool,
                            asked: String::new(),
                            ran: false,
                            passed: false,
                            output: tools::NO_TIME.to_owned(),
                        }
                    } else if let Err(why) = tools::allowed(&what) {
                        // The reference solutions, and anything outside the
                        // owner's own build, are nobody's to run or read here.
                        ToolRun {
                            tool,
                            asked: String::new(),
                            ran: false,
                            passed: false,
                            output: why,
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
                    // Not to be shown here: asked once more.
                    if let Some(why) = refused(&say, ran_code(&runs))
                        && held.is_none()
                    {
                        held = Some((say, sources, verdict));
                        prompt.push_str(why.again(hints_only));
                        continue;
                    }
                    words = Some((say, sources, verdict));
                    break;
                }
            }
        }
        // Sent back on the last turn: what it said then is judged, and withheld.
        let answer = match failed_turn {
            Some(why) => Err(why),
            None => words.or(held).ok_or_else(|| {
                "The tutor kept asking for tools and gave no answer. Ask again.".to_owned()
            }),
        };
        let (say, named, verdict) = match answer {
            Ok(answer) => answer,
            // A check that ran is shown all the same: kept with the
            // exchange, with no rung taken and no words of the model's.
            Err(why) if ran_code(&runs) => {
                let why = format!(
                    "{} {RUN_KEPT}",
                    why.trim_end_matches(" Ask again.")
                        .replace(", so nothing was kept.", ".")
                );
                for run in &mut runs {
                    run.output = context::shortened(&run.output, MAX_TOOL_OUTPUT);
                }
                let reply = Reply {
                    mode: ask.mode,
                    text: why.clone(),
                    more_hints: rung.is_some(),
                    tools: runs,
                    ran_nothing: false,
                    model: model.name(),
                    ..Reply::default()
                };
                Self::keep(&self.conn(), &ask.spot, &asked, &reply, None, 0, today)?;
                return Err(why);
            }
            Err(why) => return Err(why),
        };

        let ran_nothing = !ran_code(&runs);
        let refusal = refused(&say, !ran_nothing);
        let withheld = refusal.is_some();
        let failed = runs
            .iter()
            .any(|r| r.tool.runs_code() && r.ran && !r.passed);
        // The verdict on the owner's words stands even when the tutor's
        // own words are withheld.
        let verdict = match ask.mode {
            Mode::Check => verdict,
            _ => Verdict::None,
        };
        // Code a hint gives counts against the spot's tally.
        let given_now = if hints_only && !withheld {
            filter::code(&say).lines()
        } else {
            0
        };
        let mut said = match refusal {
            Some(why) => why.shown().to_owned(),
            None => say,
        };
        // A judgement of the owner's code, a fault or a run spoken of, that
        // no run stands behind says so. An answer that judges no code
        // (a hint's question back) carries no such line.
        let about_code = on_build || filter::holds_code(text);
        if !withheld {
            let judges_code = ask.mode == Mode::Check
                && verdict != Verdict::None
                && (about_code || place.is_run());
            let fault = filter::claims_fault(&said, about_code);
            if ran_nothing && (judges_code || fault || filter::speaks_of_run(&said)) {
                said.push_str("\n\n");
                said.push_str(filter::RAN_NOTHING);
            } else if !ran_nothing && !failed && fault {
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
        Self::keep(
            &self.conn(),
            &ask.spot,
            &asked,
            &reply,
            note,
            given_now,
            today,
        )?;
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
        prompt.push_str(&self.can_do_line());
        let system = "You are the tutor inside a learning app for one learner. Put the route below into plain, encouraging words for the learner: why this order makes sense, in at most 120 words. You may NOT add, remove, reorder or change any item, and you may not state any fact that is not in the route. Answer with ONE JSON object: {\"say\": \"<your words>\"}";
        let Said::Words { say, .. } = parse(&model.ask(system, &prompt)?)? else {
            return Err(UNREADABLE.to_owned());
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
