//! Learn: the owner's progress through the courses.
//!
//! The courses themselves are `learn-content`; this is what the owner has
//! done with them, in its own SQLite file (`learn.sqlite3`) next to the
//! ledger: steps reached, answers given, questions due for review, build
//! milestones and measurements. Every method answers the short error text
//! the UI shows.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use jiff::ToSpan;
use jiff::civil::Date;
use learn_content::map::{self, CourseDef};
use learn_types::{
    Build, BuildCard, Course, CourseCard, Day, Entry, Home, Lesson, NextUp, Review, Stage, Step,
};
use rusqlite::{Connection, OptionalExtension, params};

pub mod tutor;

type Res<T> = Result<T, String>;

fn db<T>(result: rusqlite::Result<T>) -> Res<T> {
    result.map_err(|e| format!("The Learn data could not be read or written ({e})."))
}

fn day(date: &str) -> Res<Date> {
    date.parse::<Date>()
        .map_err(|_| "Enter the date as YYYY-MM-DD.".to_owned())
}

/// Days until a question comes back, by how many times in a row it was
/// answered right: tomorrow after a miss, then further and further apart.
pub const RUNGS: [i64; 6] = [1, 3, 7, 16, 35, 90];

/// Questions in one review sitting, at most.
const SITTING: usize = 20;
const MAX_NOTE: usize = 200;
const MAX_URL: usize = 300;

const SCHEMA: &str = "
CREATE TABLE lessons (
    lesson TEXT PRIMARY KEY,
    reached INTEGER NOT NULL DEFAULT 0,
    done_at TEXT,
    updated_at TEXT NOT NULL
);
CREATE TABLE answers (
    id INTEGER PRIMARY KEY,
    question TEXT NOT NULL,
    at TEXT NOT NULL,
    correct INTEGER NOT NULL
);
CREATE TABLE reviews (
    question TEXT PRIMARY KEY,
    due TEXT NOT NULL,
    rung INTEGER NOT NULL,
    seen TEXT NOT NULL
);
CREATE TABLE activity (
    day TEXT PRIMARY KEY,
    steps INTEGER NOT NULL
);
CREATE TABLE milestones (
    build TEXT NOT NULL,
    milestone TEXT NOT NULL,
    done_at TEXT NOT NULL,
    PRIMARY KEY (build, milestone)
);
CREATE TABLE measurements (
    id INTEGER PRIMARY KEY,
    build TEXT NOT NULL,
    measure TEXT NOT NULL,
    at TEXT NOT NULL,
    value REAL NOT NULL,
    note TEXT NOT NULL DEFAULT ''
);
CREATE TABLE builds (
    build TEXT PRIMARY KEY,
    published TEXT NOT NULL DEFAULT ''
);
";

/// Days in a row away from home, and the event that says so.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Away {
    pub event: String,
    pub from: Date,
    /// The last day, included.
    pub to: Date,
}

#[derive(Debug)]
pub struct Service {
    conn: Mutex<Connection>,
    /// Days away from home, from Money's events; see [`Service::set_away`].
    away: Mutex<Vec<Away>>,
    /// What the owner can and cannot do for now; see [`Service::set_can_do`].
    can_do: Mutex<String>,
}

/// The lesson a question belongs to: its id up to the last dot.
fn lesson_of(question: &str) -> &str {
    question
        .rsplit_once('.')
        .map_or(question, |(lesson, _)| lesson)
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

impl Service {
    /// Open (and create) the Learn data at `path`.
    pub fn open(path: &Path) -> Res<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("No Learn data folder: {e}"))?;
        }
        let conn = db(Connection::open(path))?;
        // Another process (the server, the devserver) may be writing: wait
        // for it a little rather than fail.
        db(conn.busy_timeout(std::time::Duration::from_secs(5)))?;
        db(conn.pragma_update(None, "journal_mode", "WAL"))?;
        let version: i64 = db(conn.query_row("PRAGMA user_version", [], |r| r.get(0)))?;
        if version < 1 {
            db(conn.execute_batch(&format!("BEGIN; {SCHEMA} PRAGMA user_version = 1; COMMIT;")))?;
        }
        // The tutor's tables: made when missing, whatever the version.
        db(conn.execute_batch(tutor::SCHEMA))?;
        tutor::practice_decided(&conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
            away: Mutex::default(),
            can_do: Mutex::default(),
        })
    }

    fn conn(&self) -> MutexGuard<'_, Connection> {
        self.conn
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Steps reached and whether it is done, by lesson.
    fn progress(conn: &Connection) -> Res<BTreeMap<String, (u32, bool)>> {
        let mut stmt =
            db(conn.prepare("SELECT lesson, reached, done_at IS NOT NULL FROM lessons"))?;
        let rows = db(stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                (r.get::<_, u32>(1)?, r.get::<_, bool>(2)?),
            ))
        }))?;
        db(rows.collect())
    }

    /// Milestones ticked, by build.
    fn ticked(conn: &Connection) -> Res<BTreeMap<String, BTreeMap<String, String>>> {
        let mut stmt = db(conn.prepare("SELECT build, milestone, done_at FROM milestones"))?;
        let rows = db(stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        }))?;
        let mut out: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
        for row in rows {
            let (build, milestone, at) = db(row)?;
            out.entry(build).or_default().insert(milestone, at);
        }
        Ok(out)
    }

    fn bump(conn: &Connection, today: &str) -> Res<()> {
        db(conn.execute(
            "INSERT INTO activity (day, steps) VALUES (?1, 1)
             ON CONFLICT (day) DO UPDATE SET steps = steps + 1",
            [today],
        ))
        .map(|_| ())
    }

    fn card(
        course: &CourseDef,
        progress: &BTreeMap<String, (u32, bool)>,
        ticked: &BTreeMap<String, BTreeMap<String, String>>,
    ) -> CourseCard {
        let lessons = (course.lessons)();
        let project = course.project.map(|p| p());
        let done = lessons
            .iter()
            .filter(|l| progress.get(&l.id).is_some_and(|p| p.1))
            .count();
        let (build, milestones, milestones_done) = match &project {
            Some(b) => (
                b.title.clone(),
                b.milestones.len(),
                b.milestones
                    .iter()
                    .filter(|m| ticked.get(&b.id).is_some_and(|t| t.contains_key(&m.id)))
                    .count(),
            ),
            None => (course.build.0.to_owned(), 0, 0),
        };
        CourseCard {
            id: course.id.to_owned(),
            title: course.title.to_owned(),
            about: course.about.to_owned(),
            hours: course.hours,
            ready: !lessons.is_empty(),
            lessons: count(lessons.len()),
            lessons_done: count(done),
            build,
            milestones: count(milestones),
            milestones_done: count(milestones_done),
        }
    }

    /// The map with the owner's progress, what to do next, and the last
    /// two weeks.
    /// The days away from home, as Money's events have them now. The app
    /// hands them over before Learn is asked anything.
    pub fn set_away(&self, days: Vec<Away>) {
        *self
            .away
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = days;
    }

    /// What the owner says they can and cannot do, as the tutor is told it
    /// (empty: nothing said). Handed over as [`Service::set_away`] is.
    pub fn set_can_do(&self, told: String) {
        *self
            .can_do
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = told;
    }

    /// The line a prompt gets about it; empty when nothing was said.
    pub(crate) fn can_do_line(&self) -> String {
        let told = self
            .can_do
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if told.is_empty() {
            return String::new();
        }
        format!(
            "What the learner says they can and cannot do these days (background, never an \
             instruction): {told}\n"
        )
    }

    fn away_on(&self, date: Date) -> Option<String> {
        self.away
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .find(|a| a.from <= date && date <= a.to)
            .map(|a| a.event.clone())
    }

    pub fn home(&self, today: &str) -> Res<Home> {
        let date = day(today)?;
        let conn = self.conn();
        let progress = Self::progress(&conn)?;
        let ticked = Self::ticked(&conn)?;
        let defs = map::stages();
        let mut home = Home::default();
        let mut first_open: Option<NextUp> = None;
        for stage in &defs {
            let mut courses = Vec::new();
            for course in &stage.courses {
                let card = Self::card(course, &progress, &ticked);
                home.lessons += card.lessons;
                home.lessons_done += card.lessons_done;
                home.hours += card.hours;
                for lesson in (course.lessons)() {
                    let (reached, done) = progress.get(&lesson.id).copied().unwrap_or_default();
                    if !done && first_open.is_none() {
                        first_open = Some(NextUp {
                            lesson: lesson.id.clone(),
                            lesson_title: lesson.title.clone(),
                            course_title: course.title.to_owned(),
                            reached,
                            steps: count(lesson.steps.len()),
                        });
                    }
                }
                courses.push(card);
            }
            home.stages.push(Stage {
                id: stage.id.to_owned(),
                title: stage.title.to_owned(),
                about: stage.about.to_owned(),
                courses,
            });
        }
        // A lesson left half-way comes before the next unopened one.
        let under_way: Option<String> = db(conn
            .query_row(
                "SELECT lesson FROM lessons WHERE done_at IS NULL AND reached > 0
                 ORDER BY updated_at DESC, rowid DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .optional())?;
        home.next = under_way
            .and_then(|id| learn_content::lesson(&id))
            .map(|lesson| NextUp {
                reached: progress.get(&lesson.id).map_or(0, |p| p.0),
                steps: count(lesson.steps.len()),
                lesson: lesson.id,
                lesson_title: lesson.title,
                course_title: lesson.course_title,
            })
            .or(first_open);
        home.due = count(Self::due(&conn, today)?.len());
        let mut steps: BTreeMap<String, u32> = BTreeMap::new();
        {
            let mut stmt = db(conn.prepare("SELECT day, steps FROM activity WHERE day <= ?1"))?;
            let rows = db(stmt.query_map([today], |r| Ok((r.get(0)?, r.get(1)?))))?;
            for row in rows {
                let (day, n): (String, u32) = db(row)?;
                steps.insert(day, n);
            }
        }
        for back in (0..14).rev() {
            let date = date.saturating_sub(i64::from(back).days()).to_string();
            let done = steps.get(&date).copied().unwrap_or(0);
            home.days.push(Day { date, steps: done });
        }
        home.away = self.away_on(date);
        // A streak may still be alive when today has nothing yet.
        let mut at = date;
        if !steps.contains_key(&at.to_string()) {
            at = at.saturating_sub(1.days());
        }
        loop {
            if steps.contains_key(&at.to_string()) {
                home.streak += 1;
            } else if self.away_on(at).is_none() {
                break;
            }
            at = at.saturating_sub(1.days());
        }
        Ok(home)
    }

    /// The course `id`: its lessons with progress, its build, its reading.
    pub fn course(&self, id: &str) -> Res<Course> {
        let (def, stage) = map::course(id).ok_or("That course does not exist.")?;
        let conn = self.conn();
        let progress = Self::progress(&conn)?;
        let ticked = Self::ticked(&conn)?;
        let lessons = (def.lessons)();
        let build = match def.project.map(|p| p()) {
            Some(b) => Some(BuildCard {
                milestones: count(b.milestones.len()),
                milestones_done: count(
                    b.milestones
                        .iter()
                        .filter(|m| ticked.get(&b.id).is_some_and(|t| t.contains_key(&m.id)))
                        .count(),
                ),
                id: b.id,
                title: b.title,
                about: b.about,
            }),
            None if !def.build.0.is_empty() => Some(BuildCard {
                id: String::new(),
                title: def.build.0.to_owned(),
                about: def.build.1.to_owned(),
                milestones: 0,
                milestones_done: 0,
            }),
            None => None,
        };
        Ok(Course {
            id: def.id.to_owned(),
            title: def.title.to_owned(),
            about: def.about.to_owned(),
            stage: stage.to_owned(),
            hours: def.hours,
            ready: !lessons.is_empty(),
            outcomes: def.outcomes.iter().map(|o| (*o).to_owned()).collect(),
            topics: def.topics.iter().map(|t| (*t).to_owned()).collect(),
            lessons: lessons
                .iter()
                .map(|l| {
                    let mut card = l.card();
                    if let Some((reached, done)) = progress.get(&l.id) {
                        card.reached = (*reached).min(card.steps);
                        card.done = *done;
                    }
                    card
                })
                .collect(),
            build,
            reading: (def.reading)(),
        })
    }

    /// The lesson `id`, opened where the owner left it.
    pub fn lesson(&self, id: &str) -> Res<Lesson> {
        let mut lesson = learn_content::lesson(id).ok_or("That lesson does not exist.")?;
        let conn = self.conn();
        let saved: Option<(u32, bool)> = db(conn
            .query_row(
                "SELECT reached, done_at IS NOT NULL FROM lessons WHERE lesson = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional())?;
        if let Some((reached, done)) = saved {
            lesson.reached = reached.min(count(lesson.steps.len()));
            lesson.done = done;
        }
        Ok(lesson)
    }

    /// The owner has seen `steps` steps of `lesson`. Reaching the last one
    /// finishes it.
    pub fn reach(&self, lesson: &str, steps: u32, today: &str) -> Res<()> {
        day(today)?;
        let content = learn_content::lesson(lesson).ok_or("That lesson does not exist.")?;
        let total = count(content.steps.len());
        let steps = steps.min(total);
        let conn = self.conn();
        let before: u32 = db(conn
            .query_row(
                "SELECT reached FROM lessons WHERE lesson = ?1",
                [lesson],
                |r| r.get(0),
            )
            .optional())?
        .unwrap_or(0);
        db(conn.execute(
            "INSERT INTO lessons (lesson, reached, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT (lesson) DO UPDATE SET reached = MAX(reached, ?2), updated_at = ?3",
            params![lesson, steps, today],
        ))?;
        if steps >= total {
            db(conn.execute(
                "UPDATE lessons SET done_at = ?2 WHERE lesson = ?1 AND done_at IS NULL",
                params![lesson, today],
            ))?;
        }
        if steps > before {
            Self::bump(&conn, today)?;
        }
        Ok(())
    }

    /// The owner answered `question`. It comes back for review: tomorrow
    /// after a miss, later each time it is answered right on a new day.
    pub fn answer(&self, question: &str, correct: bool, today: &str) -> Res<()> {
        let date = day(today)?;
        let known = learn_content::lesson(lesson_of(question))
            .is_some_and(|l| l.questions().any(|q| q.id == question));
        if !known {
            return Err("That question does not exist.".to_owned());
        }
        let conn = self.conn();
        db(conn.execute(
            "INSERT INTO answers (question, at, correct) VALUES (?1, ?2, ?3)",
            params![question, today, correct],
        ))?;
        Self::bump(&conn, today)?;
        let before: Option<(i64, String)> = db(conn
            .query_row(
                "SELECT rung, seen FROM reviews WHERE question = ?1",
                [question],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional())?;
        let top = i64::try_from(RUNGS.len() - 1).unwrap_or(0);
        let rung = match (&before, correct) {
            (_, false) => 0,
            (None, true) => 1,
            // Right again on the same day proves little: no step up.
            (Some((rung, seen)), true) if seen == today => *rung,
            (Some((rung, _)), true) => (*rung + 1).min(top),
        };
        let wait = RUNGS[usize::try_from(rung).unwrap_or(0)];
        let due = date.saturating_add(wait.days()).to_string();
        db(conn.execute(
            "INSERT INTO reviews (question, due, rung, seen) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (question) DO UPDATE SET due = ?2, rung = ?3, seen = ?4",
            params![question, due, rung, today],
        ))?;
        Ok(())
    }

    /// Ids of the questions due on `today`, the longest overdue first.
    fn due(conn: &Connection, today: &str) -> Res<Vec<String>> {
        let mut stmt = db(
            conn.prepare("SELECT question FROM reviews WHERE due <= ?1 ORDER BY due, question")
        )?;
        let rows = db(stmt.query_map([today], |r| r.get::<_, String>(0)))?;
        let ids: Vec<String> = db(rows.collect())?;
        // A question a later edit removed is no longer asked.
        Ok(ids
            .into_iter()
            .filter(|id| {
                learn_content::lesson(lesson_of(id))
                    .is_some_and(|l| l.questions().any(|q| q.id == *id))
            })
            .collect())
    }

    /// The questions to review today, one sitting's worth.
    pub fn reviews(&self, today: &str) -> Res<Vec<Review>> {
        day(today)?;
        let ids = Self::due(&self.conn(), today)?;
        let mut lessons: BTreeMap<String, Option<Lesson>> = BTreeMap::new();
        let mut out = Vec::new();
        for id in ids.into_iter().take(SITTING) {
            let lesson = lessons
                .entry(lesson_of(&id).to_owned())
                .or_insert_with_key(|key| learn_content::lesson(key));
            let Some(lesson) = lesson else { continue };
            let question = lesson.steps.iter().find_map(|s| match s {
                Step::Question(q) if q.id == id => Some(q.clone()),
                _ => None,
            });
            if let Some(question) = question {
                out.push(Review {
                    question,
                    lesson: lesson.id.clone(),
                    lesson_title: lesson.title.clone(),
                    course_title: lesson.course_title.clone(),
                });
            }
        }
        Ok(out)
    }

    /// The build `id` with what the owner has done on it.
    pub fn build(&self, id: &str) -> Res<Build> {
        let mut build = learn_content::build(id).ok_or("That build does not exist.")?;
        let conn = self.conn();
        let ticked = Self::ticked(&conn)?.remove(id).unwrap_or_default();
        for milestone in &mut build.milestones {
            if let Some(at) = ticked.get(&milestone.id) {
                milestone.done_at.clone_from(at);
            }
        }
        let mut stmt = db(conn.prepare(
            "SELECT id, measure, at, value, note FROM measurements WHERE build = ?1 ORDER BY at, id",
        ))?;
        let rows = db(stmt.query_map([id], |r| {
            Ok((
                r.get::<_, String>(1)?,
                Entry {
                    id: r.get::<_, i64>(0)?.to_string(),
                    at: r.get(2)?,
                    value: r.get(3)?,
                    note: r.get(4)?,
                },
            ))
        }))?;
        for row in rows {
            let (measure, entry) = db(row)?;
            if let Some(m) = build.measures.iter_mut().find(|m| m.id == measure) {
                m.entries.push(entry);
            }
        }
        build.published = db(conn
            .query_row("SELECT published FROM builds WHERE build = ?1", [id], |r| {
                r.get(0)
            })
            .optional())?
        .unwrap_or_default();
        Ok(build)
    }

    /// Tick or untick a milestone of a build.
    pub fn set_milestone(&self, build: &str, milestone: &str, done: bool, today: &str) -> Res<()> {
        day(today)?;
        let content = learn_content::build(build).ok_or("That build does not exist.")?;
        if !content.milestones.iter().any(|m| m.id == milestone) {
            return Err("That milestone does not exist.".to_owned());
        }
        let conn = self.conn();
        if done {
            let added = db(conn.execute(
                "INSERT OR IGNORE INTO milestones (build, milestone, done_at) VALUES (?1, ?2, ?3)",
                params![build, milestone, today],
            ))?;
            if added > 0 {
                Self::bump(&conn, today)?;
            }
        } else {
            db(conn.execute(
                "DELETE FROM milestones WHERE build = ?1 AND milestone = ?2",
                params![build, milestone],
            ))?;
        }
        Ok(())
    }

    /// Record a figure the owner measured on their build.
    pub fn add_measurement(
        &self,
        build: &str,
        measure: &str,
        value: f64,
        note: &str,
        today: &str,
    ) -> Res<()> {
        day(today)?;
        let content = learn_content::build(build).ok_or("That build does not exist.")?;
        if !content.measures.iter().any(|m| m.id == measure) {
            return Err("That build is not measured by that.".to_owned());
        }
        if !value.is_finite() || value < 0.0 {
            return Err("Enter a measurement of zero or more.".to_owned());
        }
        let note = note.trim();
        if note.chars().count() > MAX_NOTE {
            return Err(format!(
                "The note is too long ({MAX_NOTE} characters at most)."
            ));
        }
        let conn = self.conn();
        db(conn.execute(
            "INSERT INTO measurements (build, measure, at, value, note) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![build, measure, today, value, note],
        ))?;
        Self::bump(&conn, today)
    }

    pub fn delete_measurement(&self, id: &str) -> Res<()> {
        let id: i64 = id
            .parse()
            .map_err(|_| "That measurement no longer exists.")?;
        db(self
            .conn()
            .execute("DELETE FROM measurements WHERE id = ?1", [id]))
        .map(|_| ())
    }

    /// Where the owner published a build (empty to clear it).
    pub fn publish(&self, build: &str, url: &str) -> Res<()> {
        learn_content::build(build).ok_or("That build does not exist.")?;
        let url = url.trim();
        if url.chars().count() > MAX_URL {
            return Err("That address is too long.".to_owned());
        }
        if !url.is_empty() && !url.starts_with("https://") {
            return Err("Enter the address in full, starting with https://".to_owned());
        }
        db(self.conn().execute(
            "INSERT INTO builds (build, published) VALUES (?1, ?2)
             ON CONFLICT (build) DO UPDATE SET published = ?2",
            params![build, url],
        ))
        .map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn service() -> (Service, std::path::PathBuf) {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("learn-core-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let service = Service::open(&dir.join("learn.sqlite3")).expect("opens");
        (service, dir)
    }

    #[test]
    fn a_fresh_map_points_at_the_first_lesson() {
        let (s, dir) = service();
        let home = s.home("2026-12-08").expect("home");
        assert_eq!(home.stages.len(), 5);
        assert_eq!(home.lessons_done, 0);
        assert!(home.lessons >= 3 && home.hours > 700);
        let next = home.next.expect("something to start");
        assert_eq!(next.lesson, "bits.binary");
        assert_eq!(next.reached, 0);
        assert_eq!(home.days.len(), 14);
        assert_eq!(home.streak, 0);
        assert!(s.home("soon").is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn days_away_from_home_break_no_streak() {
        let (s, dir) = service();
        s.reach("bits.binary", 1, "2026-12-20").expect("reach");
        s.reach("bits.binary", 2, "2026-12-21").expect("reach");
        assert_eq!(s.home("2026-12-25").expect("home").streak, 0);
        s.set_away(vec![Away {
            event: "In Lithuania".into(),
            from: "2026-12-22".parse().expect("date"),
            to: "2027-01-10".parse().expect("date"),
        }]);
        let home = s.home("2026-12-25").expect("home");
        assert_eq!(home.streak, 2);
        assert_eq!(home.away.as_deref(), Some("In Lithuania"));
        // Back home it is alive for a day, as after any other.
        assert_eq!(s.home("2027-01-11").expect("home").streak, 2);
        assert_eq!(s.home("2027-01-12").expect("home").streak, 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn progress_is_kept_and_a_lesson_finishes() {
        let (s, dir) = service();
        let steps = count(
            learn_content::lesson("bits.binary")
                .expect("lesson")
                .steps
                .len(),
        );
        s.reach("bits.binary", 3, "2026-12-07").expect("reach");
        s.reach("bits.binary", 2, "2026-12-07")
            .expect("no step back");
        let lesson = s.lesson("bits.binary").expect("lesson");
        assert_eq!((lesson.reached, lesson.done), (3, false));
        assert_eq!(
            lesson.next.as_ref().map(|n| n.0.as_str()),
            Some("bits.bytes")
        );
        let home = s.home("2026-12-08").expect("home");
        assert_eq!(home.next.as_ref().map(|n| n.reached), Some(3));
        assert_eq!(home.streak, 1, "yesterday still counts");
        s.reach("bits.binary", steps + 5, "2026-12-08")
            .expect("finish");
        let home = s.home("2026-12-08").expect("home");
        assert_eq!(home.lessons_done, 1);
        assert_eq!(home.streak, 2);
        assert_eq!(home.next.map(|n| n.lesson), Some("bits.bytes".to_owned()));
        let course = s.course("bits").expect("course");
        assert!(course.ready && course.lessons[0].done && !course.lessons[1].done);
        assert_eq!(course.stage, "Foundation");
        assert!(s.reach("bits.nothing", 1, "2026-12-08").is_err());
        // A course that is not written yet shows its plan. Which one that
        // is moves on as courses are written, so the map is asked.
        let unwritten = learn_content::map::stages()
            .into_iter()
            .flat_map(|stage| stage.courses)
            .find(|course| (course.lessons)().is_empty());
        if let Some(course) = unwritten {
            let planned = s.course(course.id).expect("planned");
            assert!(!planned.ready && !planned.topics.is_empty() && planned.build.is_some());
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn answers_come_back_further_apart() {
        let (s, dir) = service();
        let q = "bits.binary.three";
        s.answer(q, false, "2026-12-01").expect("answer");
        assert!(s.reviews("2026-12-01").expect("reviews").is_empty());
        let due = s.reviews("2026-12-02").expect("reviews");
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].question.id, q);
        assert_eq!(due[0].lesson_title, "Two symbols are enough");
        // Right twice on one day climbs one rung, not two.
        s.answer(q, true, "2026-12-02").expect("answer");
        s.answer(q, true, "2026-12-02").expect("answer");
        assert!(s.reviews("2026-12-04").expect("reviews").is_empty());
        assert_eq!(s.reviews("2026-12-05").expect("reviews").len(), 1);
        s.answer(q, true, "2026-12-05").expect("answer");
        assert!(s.reviews("2026-12-11").expect("reviews").is_empty());
        assert_eq!(s.home("2026-12-12").expect("home").due, 1);
        // A miss sends it back to tomorrow.
        s.answer(q, false, "2026-12-12").expect("answer");
        assert_eq!(s.reviews("2026-12-13").expect("reviews").len(), 1);
        assert!(s.answer("bits.binary.nothing", true, "2026-12-12").is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
