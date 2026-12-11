//! Practice questions for a lesson that is a gap: written by the model on
//! request, checked here before they are shown, and kept apart from what
//! the rules look at.
//!
//! What is decided in code and not by the model: whether practice is
//! offered (the lesson is among [`rules::gaps`], not set aside, and the
//! owner's option is on); what the model is told
//! ([`context::practice_prompt`]); which of its questions are shown
//! ([`check`]). Answering one writes only its own row: no progress, no
//! review, no gap and no route changes. Only the lessons' own,
//! fact-checked questions do that.

use std::time::Instant;

use learn_types::Lesson;
use learn_types::tutor::{Gap, Practice, PracticeQuestion};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;

use super::rules::{self, Seen};
use super::{ASK_DEADLINE, Model, TOO_LONG, UNREADABLE, context, text_of};
use crate::{Res, Service, day, db};

/// Questions in one set.
pub const COUNT: usize = 3;
/// Choices of one question.
pub const CHOICES: usize = 4;
/// Characters of a question, a choice and an explanation, at most.
const MAX_PROMPT: usize = 400;
const MAX_CHOICE: usize = 200;
const MAX_EXPLAIN: usize = 600;

/// Said when practice is asked for where it is not offered.
pub const NOT_OFFERED: &str = "Practice questions are offered for a lesson that is one of your gaps, with practice on in the tutor's options.";
/// Said when none of the model's questions passed the checks.
pub const NONE_PASSED: &str =
    "None of the tutor's questions passed the checks, so none are shown. Ask for new ones.";
/// Said about a question that is not in the set.
pub const NO_SUCH: &str = "That practice question is not there any more. Open the practice again.";

/// A choice as text: a string, or a number written out ("16", "2.5").
fn choice_text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.trim().to_owned()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// An index: a whole number, or a string of digits ("2").
fn index_of(value: &Value) -> Option<usize> {
    match value {
        Value::Number(n) => usize::try_from(n.as_u64()?).ok(),
        Value::String(text) => {
            let text = text.trim();
            if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            text.parse().ok()
        }
        _ => None,
    }
}

/// One question as the model wrote it, if it passes: a question, exactly
/// [`CHOICES`] choices that are filled in and all different (case and
/// spacing aside), the right one's index among them, an explanation, a
/// step (numbered from 1, as the model is shown them) that `lesson` has,
/// and nothing too long.
fn one(lesson: &Lesson, value: &Value) -> Option<PracticeQuestion> {
    let fits = |text: &str, max: usize| !text.is_empty() && text.chars().count() <= max;
    let prompt = text_of(value, "question");
    let explain = text_of(value, "explain");
    if !fits(&prompt, MAX_PROMPT) || !fits(&explain, MAX_EXPLAIN) {
        return None;
    }
    let choices: Vec<String> = value
        .get("choices")?
        .as_array()?
        .iter()
        .map(choice_text)
        .collect::<Option<_>>()?;
    if choices.len() != CHOICES || !choices.iter().all(|c| fits(c, MAX_CHOICE)) {
        return None;
    }
    let mut different: Vec<String> = choices
        .iter()
        .map(|c| {
            c.split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_lowercase()
        })
        .collect();
    different.sort();
    different.dedup();
    if different.len() != CHOICES {
        return None;
    }
    let correct = index_of(value.get("answer")?)?;
    let step = usize::try_from(value.get("step")?.as_u64()?).ok()?;
    if correct >= CHOICES || step == 0 || step > lesson.steps.len() {
        return None;
    }
    Some(PracticeQuestion {
        prompt,
        choices,
        correct,
        explain,
        step: u32::try_from(step - 1).ok()?,
        right: None,
    })
}

/// The questions in the model's `answer` that pass the checks, [`COUNT`]
/// at most, and how many did not. An answer that is not the JSON asked
/// for is refused whole.
pub fn check(lesson: &Lesson, answer: &str) -> Res<(Vec<PracticeQuestion>, u32)> {
    let value: Value = serde_json::from_str(answer.trim()).map_err(|_| UNREADABLE.to_owned())?;
    let written = value
        .get("questions")
        .and_then(Value::as_array)
        .ok_or_else(|| UNREADABLE.to_owned())?;
    let mut kept = Vec::new();
    let mut dropped = 0_u32;
    for value in written {
        if kept.len() == COUNT {
            break;
        }
        match one(lesson, value) {
            Some(question) => kept.push(question),
            None => dropped += 1,
        }
    }
    Ok((kept, dropped))
}

/// The gap of `lesson`, when practice is offered for it.
fn offered(seen: &Seen, on: bool, lesson: &str) -> Option<Gap> {
    rules::gaps(seen)
        .into_iter()
        .find(|gap| gap.lesson == lesson && gap.practice)
        .filter(|_| on)
}

impl Service {
    /// The latest set kept for `lesson`, as it was answered. A question
    /// whose step a later edit of the lesson removed is not shown.
    fn practice_in(conn: &Connection, lesson: &Lesson, practice: &mut Practice) -> Res<()> {
        let row: Option<(String, String, u32, String)> = db(conn
            .query_row(
                "SELECT at, model, dropped, questions FROM tutor_practice WHERE lesson = ?1",
                [&lesson.id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional())?;
        if let Some((at, model, dropped, questions)) = row {
            let questions: Vec<PracticeQuestion> =
                serde_json::from_str(&questions).unwrap_or_default();
            practice.questions = questions
                .into_iter()
                .filter(|q| (q.step as usize) < lesson.steps.len())
                .collect();
            practice.at = at;
            practice.model = model;
            practice.dropped = dropped;
        }
        Ok(())
    }

    /// What the rules and the option say about `lesson` on `today`: its
    /// content, and its gap when practice is offered.
    fn practice_state(&self, lesson: &str, today: &str) -> Res<(Lesson, Option<Gap>)> {
        day(today)?;
        let content = learn_content::lesson(lesson).ok_or("That lesson does not exist.")?;
        let conn = self.conn();
        let seen = Self::seen(&conn, today)?;
        let on = Self::options_in(&conn)?.generate_reviews;
        Ok((content, offered(&seen, on, lesson)))
    }

    /// The practice for `lesson`: whether it is offered, and, when it is,
    /// the latest set with what was answered.
    pub fn practice(&self, lesson: &str, today: &str) -> Res<Practice> {
        let (content, gap) = self.practice_state(lesson, today)?;
        let mut practice = Practice {
            lesson: content.id.clone(),
            lesson_title: content.title.clone(),
            offered: gap.is_some(),
            ..Practice::default()
        };
        if practice.offered {
            Self::practice_in(&self.conn(), &content, &mut practice)?;
        }
        Ok(practice)
    }

    /// Have the model write a new set for `lesson`, in place of the last.
    /// Within [`ASK_DEADLINE`], or nothing is kept.
    pub fn new_practice(&self, lesson: &str, today: &str, model: &dyn Model) -> Res<Practice> {
        self.new_practice_by(lesson, today, model, Instant::now() + ASK_DEADLINE)
    }

    /// [`Self::new_practice`], answered by `deadline`. Refused where
    /// practice is not offered; nothing is kept when the model cannot be
    /// asked, answers late, or writes nothing that passes [`check`].
    pub fn new_practice_by(
        &self,
        lesson: &str,
        today: &str,
        model: &dyn Model,
        deadline: Instant,
    ) -> Res<Practice> {
        let (content, gap) = self.practice_state(lesson, today)?;
        let gap = gap.ok_or(NOT_OFFERED)?;
        if Instant::now() >= deadline {
            return Err(TOO_LONG.to_owned());
        }
        let answer = model.ask(
            &context::practice_system(COUNT),
            &context::practice_prompt(&content, &gap.evidence),
        )?;
        if Instant::now() >= deadline {
            return Err(TOO_LONG.to_owned());
        }
        let (questions, dropped) = check(&content, &answer)?;
        if questions.is_empty() {
            return Err(NONE_PASSED.to_owned());
        }
        let json = serde_json::to_string(&questions).map_err(|e| e.to_string())?;
        db(self.conn().execute(
            "INSERT INTO tutor_practice (lesson, at, model, dropped, questions)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (lesson) DO UPDATE SET at = ?2, model = ?3, dropped = ?4, questions = ?5",
            params![content.id, today, model.name(), dropped, json],
        ))?;
        self.practice(lesson, today)
    }

    /// The owner answered question `index` of `lesson`'s set, right or
    /// not. The first answer is kept. Nothing else is written: not
    /// progress, not review, not the gaps.
    pub fn answer_practice(
        &self,
        lesson: &str,
        index: usize,
        correct: bool,
        today: &str,
    ) -> Res<Practice> {
        let (content, gap) = self.practice_state(lesson, today)?;
        if gap.is_none() {
            return Err(NOT_OFFERED.to_owned());
        }
        {
            let conn = self.conn();
            let mut practice = Practice::default();
            Self::practice_in(&conn, &content, &mut practice)?;
            let question = practice.questions.get_mut(index).ok_or(NO_SUCH)?;
            if question.right.is_none() {
                question.right = Some(correct);
                let json = serde_json::to_string(&practice.questions).map_err(|e| e.to_string())?;
                db(conn.execute(
                    "UPDATE tutor_practice SET questions = ?2 WHERE lesson = ?1",
                    params![content.id, json],
                ))?;
            }
        }
        self.practice(lesson, today)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn lesson() -> Lesson {
        learn_content::lesson("bits.bytes").expect("lesson")
    }

    fn kept(question: Value) -> Option<PracticeQuestion> {
        let (kept, _) =
            check(&lesson(), &json!({ "questions": [question] }).to_string()).expect("read");
        kept.into_iter().next()
    }

    fn written(choices: Value, answer: Value) -> Value {
        json!({
            "question": "How many values does one hex digit hold?",
            "choices": choices,
            "answer": answer,
            "explain": "Four bits make sixteen values.",
            "step": 1,
        })
    }

    #[test]
    fn numbers_as_choices_are_written_out() {
        let q = kept(written(json!([16, 8, 4, 2.5]), json!(0))).expect("kept");
        assert_eq!(q.choices, ["16", "8", "4", "2.5"]);
        // Mixed with text, too.
        let q = kept(written(json!(["sixteen", 8, "4", 2]), json!(1))).expect("kept");
        assert_eq!(q.choices, ["sixteen", "8", "4", "2"]);
        // Anything else is not a choice.
        assert!(kept(written(json!([16, 8, 4, null]), json!(0))).is_none());
        assert!(kept(written(json!([16, 8, 4, true]), json!(0))).is_none());
        assert!(kept(written(json!([16, 8, 4, [2]]), json!(0))).is_none());
    }

    #[test]
    fn an_answer_may_be_a_string_of_digits() {
        let four = json!(["16", "8", "4", "2"]);
        assert_eq!(
            kept(written(four.clone(), json!("2"))).map(|q| q.correct),
            Some(2)
        );
        assert_eq!(
            kept(written(four.clone(), json!(" 3 "))).map(|q| q.correct),
            Some(3)
        );
        for answer in [
            json!("4"),
            json!("two"),
            json!("-1"),
            json!("1.0"),
            json!(""),
            json!(1.5),
            json!(-1),
            json!(null),
        ] {
            assert!(
                kept(written(four.clone(), answer.clone())).is_none(),
                "{answer}"
            );
        }
    }

    #[test]
    fn choices_that_differ_only_in_spacing_are_the_same() {
        assert!(
            kept(written(
                json!(["two  bits", "Two bits", "4", "8"]),
                json!(0)
            ))
            .is_none()
        );
        assert!(
            kept(written(
                json!(["two\tbits", "two bits", "4", "8"]),
                json!(0)
            ))
            .is_none()
        );
        assert!(kept(written(json!([16, "16", "4", "8"]), json!(0))).is_none());
        // Different words stay different; the choice is shown as written.
        let q = kept(written(
            json!(["two  bits", "two bytes", "4", "8"]),
            json!(0),
        ))
        .expect("kept");
        assert_eq!(q.choices[0], "two  bits");
    }
}
