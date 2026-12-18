//! The tutor: what the UI asks and what it gets back.
//!
//! Lessons are fixed and fact-checked; what the tutor says is live and is
//! not. So a reply carries pointers back into the lessons ([`Source`]),
//! says what was run ([`ToolRun`]; nothing, on the web) and is shown with
//! a "not fact-checked" mark. The route and the gaps are worked out by
//! rules in `learn-core`, never by the model.

use serde::{Deserialize, Serialize};

use crate::Reading;

/// What the owner wants from the tutor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// Say it another way, pointing back into the lessons.
    #[default]
    Explain,
    /// One rung of the hint ladder; never the answer.
    Hint,
    /// Judge what the owner wrote: a prediction, an explanation in their
    /// own words, or their reasoning about their code.
    Check,
}

impl Mode {
    pub const ALL: [Self; 3] = [Self::Explain, Self::Hint, Self::Check];

    pub fn name(self) -> &'static str {
        match self {
            Self::Explain => "explain",
            Self::Hint => "hint",
            Self::Check => "check",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Explain => "Explain",
            Self::Hint => "Hint",
            Self::Check => "Check",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.name() == name)
    }
}

/// Where the owner is when they ask.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Spot {
    /// Step `step` (from 0) of a lesson.
    Lesson { lesson: String, step: u32 },
    /// A milestone of a build.
    Build { build: String, milestone: String },
}

impl Spot {
    /// Its name in Learn's data: the hint ladder and the tutor's log hang
    /// on it.
    pub fn key(&self) -> String {
        match self {
            Self::Lesson { lesson, step } => format!("lesson:{lesson}#{step}"),
            Self::Build { build, milestone } => format!("build:{build}#{milestone}"),
        }
    }

    pub fn is_build(&self) -> bool {
        matches!(self, Self::Build { .. })
    }

    /// The spot a [`Self::key`] names.
    pub fn from_key(key: &str) -> Option<Self> {
        let (kind, rest) = key.split_once(':')?;
        let (id, part) = rest.rsplit_once('#')?;
        match kind {
            "lesson" => Some(Self::Lesson {
                lesson: id.to_owned(),
                step: part.parse().ok()?,
            }),
            "build" => Some(Self::Build {
                build: id.to_owned(),
                milestone: part.to_owned(),
            }),
            _ => None,
        }
    }
}

/// A rung of the hint ladder, lowest first. Each request for a hint at
/// one spot moves one rung up; none of them is the code.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Rung {
    /// A question back, to find where the thinking stops.
    Question,
    /// Where in the lessons the answer is taught.
    Pointer,
    /// A narrower hint: what to look at, what to compare.
    Narrower,
    /// The name of the function or the idea. The last rung.
    Name,
}

impl Rung {
    pub const ALL: [Self; 4] = [Self::Question, Self::Pointer, Self::Narrower, Self::Name];

    /// 1 for the first rung.
    pub fn number(self) -> u8 {
        match self {
            Self::Question => 1,
            Self::Pointer => 2,
            Self::Narrower => 3,
            Self::Name => 4,
        }
    }

    pub fn from_number(number: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|r| r.number() == number)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Question => "A question back",
            Self::Pointer => "Where it is taught",
            Self::Narrower => "A narrower hint",
            Self::Name => "The name of the idea",
        }
    }
}

/// Which model answers. The owner chooses it in Settings, with the keys
/// (a shared setting, not Learn's); the server passes the choice on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Provider {
    #[default]
    Mistral,
    /// A place kept for Gemini: it has no key and no client yet.
    Gemini,
}

/// The tutor's options, kept in Learn: only what is Learn's own. The
/// model, its key and its name are in Settings. (Options saved with a
/// `provider` read without it.)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Options {
    /// The mode the panel opens in.
    pub default_mode: Mode,
    /// The highest rung hints may reach.
    pub top_rung: Rung,
    /// Whether the tutor offers practice questions the model writes, for
    /// a lesson that is a gap ([`Practice`]). On unless the owner turns it
    /// off; options saved without it read as on. Mistakes still bring back
    /// only the lessons' own, fact-checked questions for review.
    #[serde(default = "on")]
    pub generate_reviews: bool,
}

fn on() -> bool {
    true
}

impl Default for Options {
    fn default() -> Self {
        Self {
            default_mode: Mode::Explain,
            top_rung: Rung::Name,
            generate_reviews: true,
        }
    }
}

/// A tool the model may ask for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Tool {
    /// Read a lesson's fixed text. Works everywhere.
    LookupLesson,
    RunTests,
    Compile,
    Miri,
    Sanitizer,
}

impl Tool {
    pub const ALL: [Self; 5] = [
        Self::LookupLesson,
        Self::RunTests,
        Self::Compile,
        Self::Miri,
        Self::Sanitizer,
    ];

    /// Its name as the model writes it.
    pub fn name(self) -> &'static str {
        match self {
            Self::LookupLesson => "lookup_lesson",
            Self::RunTests => "run_tests",
            Self::Compile => "compile",
            Self::Miri => "miri",
            Self::Sanitizer => "sanitizer",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::LookupLesson => "Look up a lesson",
            Self::RunTests => "Run the tests",
            Self::Compile => "Compile",
            Self::Miri => "Miri",
            Self::Sanitizer => "Sanitizers",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.name() == name)
    }

    /// Whether it runs the owner's code (and so can show it wrong).
    pub fn runs_code(self) -> bool {
        !matches!(self, Self::LookupLesson)
    }
}

/// Whether a tool can be used from where the tutor is running.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ToolState {
    pub tool: Tool,
    pub available: bool,
    /// Why not, in a line; empty when it is available.
    pub why: String,
}

/// One use of a tool while answering.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ToolRun {
    pub tool: Tool,
    /// What it was asked ("bits.cache", "cargo test m1").
    pub asked: String,
    /// Whether it ran at all (false: not available here, or refused).
    pub ran: bool,
    /// Whether what ran passed; meaningless when it did not run.
    pub passed: bool,
    /// What came back, shortened.
    pub output: String,
}

/// A place in the fixed lessons a reply points back to.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Source {
    pub lesson: String,
    pub lesson_title: String,
    /// The step to open at (from 0), when one is meant.
    pub step: Option<u32>,
}

/// How the tutor judged what the owner wrote in Check.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// Nothing was judged.
    #[default]
    None,
    Right,
    Partly,
    Wrong,
}

impl Verdict {
    pub fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Right => "right",
            Self::Partly => "partly",
            Self::Wrong => "wrong",
        }
    }

    pub fn from_name(name: &str) -> Self {
        match name {
            "right" => Self::Right,
            "partly" => Self::Partly,
            "wrong" => Self::Wrong,
            _ => Self::None,
        }
    }

    /// A mistake: it brings questions back for review.
    pub fn is_mistake(self) -> bool {
        matches!(self, Self::Partly | Self::Wrong)
    }
}

/// What the tutor wants from the owner before it says more.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Wants {
    #[default]
    Nothing,
    /// What the owner expects to happen, before it is run or discussed.
    Prediction,
    /// The idea again in the owner's own words.
    ExplainBack,
}

/// A question to the tutor.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Ask {
    pub spot: Spot,
    pub mode: Mode,
    /// What the owner typed; may be empty for a hint.
    #[serde(default)]
    pub text: String,
    /// In Check: what the owner expects to happen, given before the run.
    #[serde(default)]
    pub prediction: String,
}

/// The tutor's answer. Live, and not fact-checked.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Reply {
    pub mode: Mode,
    /// The words, in the lesson markup.
    pub text: String,
    /// The rung this hint is on.
    pub rung: Option<Rung>,
    /// Whether another request would climb further.
    pub more_hints: bool,
    pub sources: Vec<Source>,
    pub tools: Vec<ToolRun>,
    /// No tool ran the owner's code for this answer.
    pub ran_nothing: bool,
    /// The model's words were withheld (too much code for a hint).
    pub withheld: bool,
    pub verdict: Verdict,
    pub wants: Wants,
    /// Fact-checked questions this exchange sent back to Review.
    pub requeued: Vec<String>,
    /// Which model wrote it ("mistral-small-latest"); empty when the
    /// words are the app's own.
    pub model: String,
}

/// One exchange with the tutor, as kept in Learn's data.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Exchange {
    pub at: String,
    pub asked: String,
    pub reply: Reply,
}

/// What the tutor panel needs to draw itself at one spot.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Panel {
    pub options: Options,
    pub tools: Vec<ToolState>,
    /// The modes offered here (a build has no Explain).
    pub modes: Vec<Mode>,
    /// Whether a check here starts with a prediction (something is run).
    pub predict: bool,
    /// The rung the last hint here was on.
    pub rung: Option<Rung>,
    /// The exchanges at this spot, oldest first.
    pub log: Vec<Exchange>,
    /// The folder that holds the owner's builds, where the tools that run
    /// code run them: only where they can (the desktop app in local
    /// mode), empty until the owner sets it. Absent elsewhere.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub builds_folder: Option<String>,
}

/// What a line of the route asks the owner to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Move {
    /// Answer the questions that are due.
    Review,
    /// Go back to a lesson that did not hold.
    Back,
    /// Carry on with the lesson under way, or start the next.
    Next,
    /// Work on a build's next milestone.
    Build,
}

/// One line of the route, with the rule's reason.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct RouteItem {
    pub what: Move,
    /// The lesson or build meant; empty for a review.
    pub id: String,
    pub title: String,
    /// The rule that put it here, in a sentence.
    pub why: String,
    /// What the rule saw: question ids, counts, dates.
    pub evidence: Vec<String>,
}

/// What to do now, in order, worked out by rules from saved progress.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Route {
    pub items: Vec<RouteItem>,
}

/// Where a gap was seen.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Evidence {
    /// A question of a lesson step, missed.
    Question {
        question: String,
        lesson: String,
        step: u32,
        missed: u32,
        asked: u32,
        last_missed: String,
    },
    /// A build's test that needed the whole hint ladder, or whose
    /// reasoning the tutor judged wrong.
    BuildTest {
        build: String,
        milestone: String,
        /// The command that runs the test.
        check: String,
        what: String,
        at: String,
    },
    /// An explanation at a lesson step that the tutor judged wrong.
    Step {
        lesson: String,
        step: u32,
        what: String,
        at: String,
    },
}

/// What to do about a gap; the owner decides.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Proposal {
    /// Read outside the course: the course's own reading list.
    Reading { reading: Vec<Reading> },
    /// The lesson there is did not hold twice: one more is worth writing.
    NewLesson { about: String },
}

/// What the owner decided about a gap.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    #[default]
    Open,
    /// "I will read"; or "yes, write that lesson" (it goes on a list,
    /// nothing is generated).
    Accepted,
    Dismissed,
}

impl Decision {
    pub fn name(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Accepted => "accepted",
            Self::Dismissed => "dismissed",
        }
    }

    pub fn from_name(name: &str) -> Self {
        match name {
            "accepted" => Self::Accepted,
            "dismissed" => Self::Dismissed,
            _ => Self::Open,
        }
    }
}

/// Something the owner has not got hold of yet, with what shows it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Gap {
    /// The lesson it belongs to: also the gap's name.
    pub lesson: String,
    pub lesson_title: String,
    pub course_title: String,
    /// The ideas that lesson carries.
    pub concepts: Vec<String>,
    pub evidence: Vec<Evidence>,
    pub proposal: Proposal,
    pub decision: Decision,
    /// Whether practice questions are offered for it: it is not set
    /// aside, and the owner's option is on.
    #[serde(default)]
    pub practice: bool,
}

/// A multiple-choice question the model wrote for a lesson that is a gap.
/// Live and not fact-checked: answering it changes no progress, no review
/// and no gap.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct PracticeQuestion {
    pub prompt: String,
    /// Four, all different.
    pub choices: Vec<String>,
    /// The right one, from 0.
    pub correct: usize,
    pub explain: String,
    /// The lesson step (from 0) it points back to.
    pub step: u32,
    /// Whether the owner's first answer was right, once answered.
    #[serde(default)]
    pub right: Option<bool>,
}

/// The practice for one lesson: whether it is offered, and the latest set
/// of questions with what was answered.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Practice {
    pub lesson: String,
    pub lesson_title: String,
    /// The lesson is a gap not set aside, and the option is on.
    pub offered: bool,
    /// The latest set; empty when none was written yet.
    pub questions: Vec<PracticeQuestion>,
    /// Questions the model wrote that did not pass the checks.
    pub dropped: u32,
    /// Which model wrote them.
    pub model: String,
    /// The day they were written.
    pub at: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spot_is_its_key() {
        for spot in [
            Spot::Lesson {
                lesson: "bits.cache".into(),
                step: 7,
            },
            Spot::Build {
                build: "riscv".into(),
                milestone: "m1_decode".into(),
            },
        ] {
            assert_eq!(Spot::from_key(&spot.key()), Some(spot));
        }
        assert_eq!(Spot::from_key("lesson:bits.cache"), None);
        assert_eq!(Spot::from_key("lesson:bits.cache#x"), None);
        assert_eq!(Spot::from_key("else:a#1"), None);
    }

    #[test]
    fn names_read_back() {
        for mode in Mode::ALL {
            assert_eq!(Mode::from_name(mode.name()), Some(mode));
        }
        for tool in Tool::ALL {
            assert_eq!(Tool::from_name(tool.name()), Some(tool));
            assert_eq!(tool.runs_code(), tool != Tool::LookupLesson);
        }
        for rung in Rung::ALL {
            assert_eq!(Rung::from_number(rung.number()), Some(rung));
        }
        assert_eq!(Rung::from_number(0), None);
        assert!(Rung::Question < Rung::Name);
        for verdict in [
            Verdict::None,
            Verdict::Right,
            Verdict::Partly,
            Verdict::Wrong,
        ] {
            assert_eq!(Verdict::from_name(verdict.name()), verdict);
        }
        assert!(Verdict::Partly.is_mistake() && !Verdict::Right.is_mistake());
        let options = Options::default();
        assert!(options.generate_reviews, "practice is on unless turned off");
        assert_eq!(options.top_rung, Rung::Name);
    }
}
