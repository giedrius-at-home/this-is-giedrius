//! The daily spending email's settings and status (Python
//! `SpendingEmailSettings`, configured there through `PFA_*` variables).

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::report::Currency;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum SmtpSecurity {
    /// TLS from the first byte (port 465).
    #[default]
    Ssl,
    /// Plain connection upgraded with STARTTLS (port 587).
    Starttls,
}

/// `email_settings.payload_json`. The SMTP password is not here: it lives in
/// the secret store and never reaches the UI.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(default)]
pub struct EmailSettings {
    /// `PFA_SPENDING_EMAIL_ENABLED` (off until the owner turns it on).
    pub enabled: bool,
    /// `PFA_SPENDING_EMAIL_TO`.
    pub recipient: String,
    /// `PFA_SPENDING_EMAIL_FROM`; empty sends from the username.
    pub sender: String,
    pub smtp_host: String,
    pub smtp_port: u16,
    pub smtp_security: SmtpSecurity,
    pub username: String,
    /// `PFA_SPENDING_EMAIL_HOUR`: the local hour after which the day's email
    /// may go out.
    pub hour: u8,
    /// `PFA_SPENDING_FORECAST_DIGEST`: on quiet days, send the forecast.
    pub daily_digest: bool,
    /// Let Mistral write Gisel's opening lines (without figures); off, or
    /// when the model fails, fixed copy is used. Saved as `ollama` before.
    #[serde(alias = "ollama")]
    pub ai_writer: bool,
    /// Email each new goal or budget alert (80% used, over plan) as it
    /// happens: how the phone hears of them when the app runs as the server.
    pub alerts: bool,
    /// The daily email in the app's dark look; off is the light one.
    pub dark: bool,
}

impl Default for EmailSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            recipient: String::new(),
            sender: String::new(),
            smtp_host: "smtp.gmail.com".into(),
            smtp_port: 465,
            smtp_security: SmtpSecurity::Ssl,
            username: String::new(),
            hour: 20,
            daily_digest: true,
            ai_writer: true,
            alerts: false,
            dark: true,
        }
    }
}

/// Settings → Notifications → Daily email.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct EmailStatus {
    pub settings: EmailSettings,
    /// Whether a password is stored in the secret store.
    pub password_set: bool,
    /// When the last risk email and the last forecast digest went out (UTC).
    pub last_alert: Option<String>,
    pub last_digest: Option<String>,
    /// When the daily slot last completed (UTC).
    pub last_run: Option<String>,
}

/// One device's Web Push subscription, as the browser's `PushSubscription`
/// gives it (`endpoint`, `keys.p256dh`, `keys.auth`, both base64url), plus
/// the page origin it was made on (the VAPID `sub`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct PushSubscription {
    pub endpoint: String,
    pub p256dh: String,
    pub auth: String,
    #[serde(default)]
    pub origin: String,
}

/// Settings → Notifications → Phone notifications.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct PushStatus {
    /// The server's VAPID public key (base64url), for `pushManager.subscribe`;
    /// `None` where push is not offered (the Mac app).
    pub public_key: Option<String>,
    /// The push endpoints subscribed, by their service's host only.
    pub devices: Vec<String>,
}

/// One plan group's day: what went out today against what the rest of the
/// month allows per day.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DayGroup {
    pub group: String,
    pub spent: Decimal,
    pub allowance: Decimal,
}

/// Today in one currency.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DayTotal {
    pub currency: Currency,
    /// Spent today in groups with a plan limit.
    pub spent: Decimal,
    /// What those limits allow today: what is left of each, spread over the
    /// days left in the month (today included).
    pub allowance: Decimal,
    /// `spent - allowance` when positive.
    pub over_by: Decimal,
    /// The groups that went over today, most first.
    pub groups: Vec<DayGroup>,
}

/// A purchase today in a group the owner marks avoidable.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AvoidablePurchase {
    pub merchant: String,
    pub group: String,
    pub amount: Decimal,
    pub currency: Currency,
    /// Local `HH:MM`, when the card memo gave it.
    pub time: Option<String>,
    /// What could have been done instead ("cooking at home").
    pub instead: String,
}

/// The evening's overspend summary (Overview → Today, the phone, the email).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(default)]
pub struct DaySummary {
    /// Local date.
    pub date: String,
    pub totals: Vec<DayTotal>,
    /// Largest first.
    pub avoidable: Vec<AvoidablePurchase>,
}

impl DaySummary {
    /// Whether any currency went over today's allowance.
    pub fn over(&self) -> bool {
        self.totals.iter().any(|t| t.over_by > Decimal::ZERO)
    }
}

/// A spending group and whether its purchases count as avoidable.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AvoidableGroup {
    pub group: String,
    pub avoidable: bool,
    /// Whether that is the default from the group's name (no tick saved).
    pub default: bool,
}

// ---------------------------------------------------------------------------
// Gisel's daily voice brief

/// Who talks: both are laid-back Spaniards; only the name and the default
/// voice differ.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Persona {
    /// A woman from Spain; Mistral's Elena (Spanish).
    #[default]
    Gisel,
    /// A guy from Spain; Mistral's Jordi (Catalan).
    Rafael,
}

impl Persona {
    pub fn name(self) -> &'static str {
        match self {
            Self::Gisel => "Gisel",
            Self::Rafael => "Rafael",
        }
    }

    /// The Mistral voice (slug) used unless the owner picks another.
    pub fn default_voice(self) -> &'static str {
        match self {
            Self::Gisel => "voice_483",
            Self::Rafael => "voice_3143",
        }
    }

    /// The default voice's name, for the picker.
    pub fn default_voice_name(self) -> &'static str {
        match self {
            Self::Gisel => "Elena",
            Self::Rafael => "Jordi",
        }
    }
}

/// How long the brief runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum BriefLength {
    /// About 45 seconds.
    Short,
    #[default]
    Normal,
    Long,
}

impl BriefLength {
    /// The words the prompt asks for.
    pub fn words(self) -> (usize, usize) {
        match self {
            Self::Short => (45, 85),
            Self::Normal => (70, 140),
            Self::Long => (120, 200),
        }
    }
}

/// Expressiveness the speech starts at: 2.0, in tenths.
pub const DEFAULT_EXPRESSIVENESS: u8 = 20;

/// The range Voxtral 3.1 takes, in tenths: 1.0 (calm) to 4.0 (most
/// expressive).
pub const EXPRESSIVENESS_RANGE: std::ops::RangeInclusive<u8> = 10..=40;

/// Settings → Notifications → Daily voice brief. Every field has a default, so
/// settings saved by older builds still load.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(default)]
pub struct BriefSettings {
    /// Off until the owner turns it on.
    pub enabled: bool,
    /// The local hour after which the day's brief goes out.
    pub hour: u8,
    /// Speak it (Mistral Voxtral); off sends the text only.
    pub voice: bool,
    pub persona: Persona,
    /// A Mistral voice id or slug; empty is the persona's own voice.
    pub voice_id: String,
    /// How lively the voice is, in tenths: 10 (calm) to 40 (most expressive).
    pub expressiveness: u8,
    pub length: BriefLength,
    /// Switch to the voice's mood version that fits the day (Paul, Oliver
    /// and Marie have them; Elena and Jordi do not).
    pub match_mood: bool,
    /// The owner's own words on how the persona talks (at most 300
    /// characters, no digits); added to the prompt.
    pub style: String,
    /// About the owner, in their own words ("in Lithuania I stay with my
    /// parents and hardly spend"): background for everything the persona
    /// writes. Empty: nothing.
    pub about: String,
    /// Also send the brief on Telegram, from the speaking persona's own bot.
    pub telegram: bool,
    /// The owner's Telegram chat id; empty until it is found from the first
    /// message they send a bot (in a private chat it is the same for both).
    pub telegram_chat: String,
    /// What the persona calls the owner; filled from their Telegram first
    /// name when the chat is found, editable. Empty: no name.
    pub owner_name: String,
    /// Send a GIF that fits the day after the Telegram brief (GIPHY).
    pub gif: bool,
}

impl Default for BriefSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            hour: 8,
            voice: true,
            persona: Persona::default(),
            voice_id: String::new(),
            expressiveness: DEFAULT_EXPRESSIVENESS,
            length: BriefLength::default(),
            match_mood: true,
            style: String::new(),
            about: String::new(),
            telegram: false,
            telegram_chat: String::new(),
            owner_name: String::new(),
            gif: true,
        }
    }
}

impl BriefSettings {
    /// The voice chosen: the owner's pick, else the persona's own.
    pub fn chosen_voice(&self) -> &str {
        Some(self.voice_id.trim())
            .filter(|v| !v.is_empty())
            .unwrap_or(self.persona.default_voice())
    }

    pub fn expressiveness(&self) -> f64 {
        let r = EXPRESSIVENESS_RANGE;
        f64::from(self.expressiveness.clamp(*r.start(), *r.end())) / 10.0
    }
}

/// The emotions Voxtral TTS 3 takes inline, as `[emotion=warm]`.
pub const EMOTION_TAGS: [&str; 34] = [
    "amused",
    "angry",
    "anxious",
    "apologetic",
    "appreciative",
    "assertive",
    "bored",
    "calm",
    "confident",
    "confused",
    "critical",
    "curious",
    "determined",
    "disappointed",
    "disgusted",
    "excited",
    "frustrated",
    "grateful",
    "happy",
    "hopeful",
    "playful",
    "proud",
    "reflective",
    "resigned",
    "sad",
    "sarcastic",
    "skeptical",
    "somber",
    "surprised",
    "tense",
    "tired",
    "urgent",
    "warm",
    "wistful",
];

/// The speeds Voxtral TTS 3 takes inline, as `[pace=slow]`.
pub const PACE_TAGS: [&str; 5] = ["very-slow", "slow", "moderate", "fast", "very-fast"];

/// The sounds a brief may make, as `[chuckle]`.
pub const SOUND_TAGS: [&str; 9] = [
    "um",
    "uh",
    "laugh",
    "laugh hard",
    "breath",
    "sigh",
    "chuckle",
    "gasp",
    "throat clearing",
];

/// The silences Voxtral TTS 3.1 takes, as `[pause]`.
pub const PAUSE_TAGS: [&str; 2] = ["pause", "pause=long"];

/// Whether `inner` (what is between the brackets) is a tag Voxtral knows.
pub fn known_tag(inner: &str) -> bool {
    if PAUSE_TAGS.contains(&inner) {
        return true;
    }
    match inner.split_once('=') {
        Some(("emotion", v)) => EMOTION_TAGS.contains(&v),
        Some(("pace", v)) => PACE_TAGS.contains(&v),
        Some(_) => false,
        None => SOUND_TAGS.contains(&inner),
    }
}

/// The script as words to read: every `[...]` tag taken out and the spaces
/// tidied.
pub fn plain_script(script: &str) -> String {
    let mut out = String::with_capacity(script.len());
    let mut depth = 0usize;
    for c in script.chars() {
        match c {
            '[' => {
                depth += 1;
                out.push(' ');
            }
            ']' if depth > 0 => depth -= 1,
            c if depth == 0 => out.push(c),
            _ => {}
        }
    }
    let joined = out.split_whitespace().collect::<Vec<_>>().join(" ");
    [" ,", " .", " …", " ?", " !"]
        .iter()
        .fold(joined, |t, p| t.replace(p, &p[1..]))
}

/// `"Paul - Happy"` → `("Paul", Some("happy"))`; `"gb_oliver_sad"` →
/// `("gb_oliver", Some("sad"))` when `moods` names it. The base without a
/// mood otherwise.
pub fn split_mood<'a>(name: &'a str, moods: &[&str]) -> (&'a str, Option<String>) {
    if let Some((base, mood)) = name.rsplit_once(" - ") {
        return (base.trim(), Some(mood.trim().to_lowercase()));
    }
    if let Some((base, mood)) = name.rsplit_once('_')
        && moods.contains(&mood.to_lowercase().as_str())
    {
        return (base, Some(mood.to_lowercase()));
    }
    (name.trim(), None)
}

/// Every mood a voice version may carry.
pub const MOODS: [&str; 11] = [
    "neutral",
    "happy",
    "cheerful",
    "excited",
    "confident",
    "curious",
    "sad",
    "frustrated",
    "angry",
    "calm",
    "serious",
];

/// The mood versions of `voice` (by id or slug) in `voices`: empty when it
/// has none.
pub fn mood_versions<'a>(voice: &str, voices: &'a [VoiceOption]) -> Vec<(&'a VoiceOption, String)> {
    let Some(chosen) = voices.iter().find(|v| v.id == voice || v.slug == voice) else {
        return Vec::new();
    };
    let base_of = |v: &VoiceOption| {
        let (b, m) = split_mood(&v.name, &MOODS);
        if m.is_some() {
            return (b.to_owned(), m);
        }
        let (b, m) = split_mood(&v.slug, &MOODS);
        (b.to_owned(), m)
    };
    let (base, mood) = base_of(chosen);
    if mood.is_none() {
        return Vec::new();
    }
    voices
        .iter()
        .filter_map(|v| {
            let (b, m) = base_of(v);
            (b == base).then_some((v, m?))
        })
        .collect()
}

/// How much is left in the plan in one currency, as Gisel says it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct BriefLeft {
    /// What the plan groups still allow this month ("€412").
    pub left: String,
    /// Spread over the days left ("€68").
    pub per_day: String,
    pub days_left: i64,
    /// The limits the owner set for the month, added up ("€305").
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub cap: String,
    /// "inside the cap" or "ahead of the cap": what is spent against the
    /// part of the month that has passed.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub pace: String,
}

/// A plan group close to or over its limit.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct BriefGroup {
    pub group: String,
    pub used_percent: i64,
    /// What is left ("€20"; "€0" when over).
    pub left: String,
}

/// A bill due in the next week.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct BriefBill {
    pub name: String,
    /// "today", "tomorrow" or the weekday ("Friday").
    pub due: String,
    pub amount: String,
}

/// One habit: the last seven days against the four weeks before.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct BriefHabit {
    pub group: String,
    pub last_week: String,
    pub usual_week: String,
    /// Positive: more than usual.
    pub change_percent: i64,
    /// "up", "down" or "steady".
    pub direction: String,
    /// Weeks in a row the spending moved this way (1 = just this week).
    pub weeks_in_a_row: i64,
}

/// An event on now or just over, so the persona knows what the money was
/// for.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct BriefEvent {
    pub name: String,
    /// The owner's own words on it; empty when there are none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// "on now, last day today", "on now, 3 days to go after today",
    /// "ended yesterday" or "ended 4 days ago".
    pub when: String,
    /// What it has cost so far ("€640"); empty when nothing yet.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub spent: String,
    /// The owner is away from home on its days.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub away: bool,
    /// There is no gym on its days.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_gym: bool,
}

/// How [`BriefEvent::when`] starts for an event that is on.
pub const ON_NOW: &str = "on now";

impl BriefEvent {
    pub fn is_on(&self) -> bool {
        self.when.starts_with(ON_NOW)
    }
}

/// One topic of the state: summed-up lines, never a transaction.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct StateTopic {
    pub topic: String,
    pub lines: Vec<String>,
}

/// The whole picture at the moment a model is asked: every summary Money
/// and Move have.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(default)]
pub struct State {
    pub money: Vec<StateTopic>,
    /// Gym, food, body and watch.
    pub moves: Vec<StateTopic>,
    /// Lessons, reviews and builds.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub learn: Vec<StateTopic>,
}

impl State {
    pub fn is_empty(&self) -> bool {
        self.money.is_empty() && self.moves.is_empty() && self.learn.is_empty()
    }
}

/// What Move and Learn tell the daily brief.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MoveNews {
    /// How the habits are going, as its own lines.
    pub habits: Vec<String>,
    /// Its part of the state.
    pub state: Vec<StateTopic>,
    /// Learn's part of the state.
    pub learn: Vec<StateTopic>,
}

fn is_zero(n: &i64) -> bool {
    *n == 0
}

/// Everything Gisel may talk about today. Amounts are already words to
/// say; she may use no number that is not here.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(default)]
pub struct BriefFacts {
    pub date: String,
    pub weekday: String,
    pub left: Vec<BriefLeft>,
    pub over_limit: Vec<BriefGroup>,
    pub near_limit: Vec<BriefGroup>,
    pub bills_soon: Vec<BriefBill>,
    /// What went out yesterday, per currency ("€34").
    pub spent_yesterday: Vec<String>,
    /// Whole days in a row up to yesterday without any everyday purchase,
    /// events included; 0 also when the bank data is too old to tell.
    #[serde(skip_serializing_if = "is_zero")]
    pub days_without_spending: i64,
    /// The groups whose week changed most, largest change first.
    pub habits: Vec<BriefHabit>,
    /// Avoidable spending as a whole (eating out, coffee, shopping...).
    pub avoidable: Option<BriefHabit>,
    /// Events on now or over this month or in the last week. What they cost
    /// is in none of the figures above.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub events: Vec<BriefEvent>,
    /// How the gym and food habits are going, as Move's own lines
    /// (`move_core::newsletter`); empty when Move has nothing to say.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub move_habits: Vec<String>,
    /// What the owner wrote about themselves in the settings.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub about: String,
    /// What the owner says they can and cannot do for now (My day's note).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub can_do: String,
    /// The whole picture behind the facts above.
    #[serde(skip_serializing_if = "State::is_empty")]
    pub state: State,
    /// What was said on the last days, for the writer to steer away from:
    /// not a fact, so it is neither sent as one nor kept.
    #[serde(skip)]
    pub recent: Vec<String>,
}

/// One day's brief, without the audio.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Brief {
    /// Local date.
    pub date: String,
    /// UTC, RFC 3339.
    pub created_at: String,
    pub title: String,
    pub script: String,
    /// "mistral" or "fixed" (Mistral unavailable).
    pub source: String,
    pub has_audio: bool,
    #[serde(default)]
    pub facts: BriefFacts,
    /// The voice that spoke it (empty when there is no audio).
    #[serde(default)]
    pub voice_id: String,
    /// Who spoke: "Gisel" or "Rafael".
    #[serde(default)]
    pub persona: String,
    /// A short GIPHY search for the reaction GIF that fits the day
    /// ("slow clap"); empty for none.
    #[serde(default)]
    pub gif: String,
}

/// "Preview" in the settings card: a brief from the form as it stands,
/// neither saved nor sent.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct BriefPreview {
    pub brief: Brief,
    /// The MP3, base64.
    pub audio: Option<String>,
}

/// One of Mistral's voices (preset or the owner's own), for the picker.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct VoiceOption {
    pub id: String,
    /// Mistral's short name ("voice_483", "gb_oliver_sad"); either works as
    /// the voice id.
    #[serde(default)]
    pub slug: String,
    pub name: String,
    pub languages: Vec<String>,
    #[serde(default)]
    pub gender: Option<String>,
    /// A voice the owner cloned in Mistral Studio (not a preset).
    #[serde(default)]
    pub custom: bool,
}

/// The brief's settings card and player.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct BriefStatus {
    pub settings: BriefSettings,
    pub latest: Option<Brief>,
    /// Empty when Mistral has no key or could not be reached.
    #[serde(default)]
    pub voices: Vec<VoiceOption>,
    /// Whether Gisel's and Rafael's Telegram bot tokens are stored (the
    /// tokens never reach the UI).
    #[serde(default)]
    pub telegram_gisel: bool,
    #[serde(default)]
    pub telegram_rafael: bool,
    /// Whether the GIPHY key is stored.
    #[serde(default)]
    pub giphy: bool,
}

// ---------------------------------------------------------------------------
// The daily email: charts the app draws and the layout the persona picks

/// The colours of the app's two looks, as red, green and blue: the design
/// tokens (`design/tokens`), which a mail client cannot read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub page: Rgb,
    pub card: Rgb,
    pub card_strong: Rgb,
    pub soft: Rgb,
    pub contrast: Rgb,
    pub fg: Rgb,
    pub fg_muted: Rgb,
    pub fg_on_contrast: Rgb,
    pub border: Rgb,
    pub positive: Rgb,
    pub over: Rgb,
    /// `chart-1` to `chart-6`.
    pub chart: [Rgb; 6],
    pub chart_fixed: Rgb,
    pub chart_free: Rgb,
    pub chart_limit: Rgb,
    pub chart_grid: Rgb,
    pub chart_axis: Rgb,
}

pub type Rgb = (u8, u8, u8);

/// A colour as CSS writes it ("#6288cf").
pub fn hex(rgb: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", rgb.0, rgb.1, rgb.2)
}

impl Palette {
    pub const LIGHT: Self = Self {
        page: (0xf4, 0xf3, 0xef),
        card: (0xfb, 0xfa, 0xf7),
        card_strong: (0xff, 0xff, 0xff),
        soft: (0xee, 0xed, 0xe8),
        contrast: (0x29, 0x2a, 0x2d),
        fg: (0x22, 0x22, 0x1f),
        fg_muted: (0x56, 0x56, 0x4f),
        fg_on_contrast: (0xf4, 0xf3, 0xef),
        border: (0xdf, 0xde, 0xd8),
        positive: (0x4c, 0x8a, 0x69),
        over: (0xef, 0x61, 0x3d),
        chart: [
            (0x62, 0x88, 0xcf),
            (0x41, 0x83, 0x45),
            (0x81, 0x3f, 0x74),
            (0xc3, 0x70, 0x4f),
            (0x00, 0x9e, 0x9f),
            (0x90, 0x6b, 0x00),
        ],
        chart_fixed: (0x8b, 0x87, 0x7c),
        chart_free: (0xd9, 0xd7, 0xcf),
        chart_limit: (0xa6, 0x9f, 0x8d),
        chart_grid: (0xdf, 0xde, 0xd8),
        chart_axis: (0x68, 0x67, 0x60),
    };

    pub const DARK: Self = Self {
        page: (0x1e, 0x1f, 0x1c),
        card: (0x27, 0x28, 0x24),
        card_strong: (0x2c, 0x2d, 0x29),
        soft: (0x33, 0x34, 0x2f),
        contrast: (0xf1, 0xf0, 0xeb),
        fg: (0xf1, 0xf0, 0xeb),
        fg_muted: (0xaa, 0xa9, 0xa2),
        fg_on_contrast: (0x1e, 0x1f, 0x1c),
        border: (0x3b, 0x3c, 0x37),
        positive: (0x78, 0xbd, 0x94),
        over: (0xff, 0x79, 0x56),
        chart: [
            (0x69, 0x93, 0xe0),
            (0x3e, 0x87, 0x43),
            (0xad, 0x61, 0x9e),
            (0xd3, 0x78, 0x53),
            (0x00, 0xa1, 0xa2),
            (0xa2, 0x79, 0x00),
        ],
        chart_fixed: (0x8f, 0x8c, 0x82),
        chart_free: (0x55, 0x56, 0x50),
        chart_limit: (0x8a, 0x86, 0x79),
        chart_grid: (0x3b, 0x3c, 0x37),
        chart_axis: (0xaa, 0xa9, 0xa2),
    };

    /// The dark look or the light one.
    pub fn of(dark: bool) -> &'static Self {
        if dark { &Self::DARK } else { &Self::LIGHT }
    }
}

/// How a chart is drawn: the app's own charts (`ds/charts`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ChartKind {
    /// Lines over a category axis (`LineChart`).
    #[default]
    Line,
    /// Upright bars over a category axis, side by side or stacked
    /// (`BarChart`).
    Bars,
    /// One row per label: the first series against the second, its limit
    /// (`BudgetBar`), drawn as table cells with the row's text beside it.
    Rows,
}

/// The colour a series is drawn in, by the app's token.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ChartColor {
    #[default]
    One,
    Two,
    Three,
    Four,
    Five,
    Six,
    Fixed,
    Free,
    Limit,
    Muted,
    Positive,
    Over,
}

impl ChartColor {
    pub fn rgb(self, palette: &Palette) -> Rgb {
        match self {
            Self::One => palette.chart[0],
            Self::Two => palette.chart[1],
            Self::Three => palette.chart[2],
            Self::Four => palette.chart[3],
            Self::Five => palette.chart[4],
            Self::Six => palette.chart[5],
            Self::Fixed => palette.chart_fixed,
            Self::Free => palette.chart_free,
            Self::Limit => palette.chart_limit,
            Self::Muted => palette.fg_muted,
            Self::Positive => palette.positive,
            Self::Over => palette.over,
        }
    }

    /// The colour of the `index`-th series when none is named.
    pub fn nth(index: usize) -> Self {
        [
            Self::One,
            Self::Two,
            Self::Three,
            Self::Four,
            Self::Five,
            Self::Six,
        ][index % 6]
    }
}

/// How a line runs between its points.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ChartLine {
    #[default]
    Smooth,
    Straight,
    Step,
    Dashed,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ChartSeries {
    pub name: String,
    /// One value per label; `None` where there is none (yet).
    pub values: Vec<Option<f64>>,
    pub color: ChartColor,
    pub line: ChartLine,
}

/// A chart of the daily email, made by the app from its own figures and
/// drawn like the same chart in the app. The persona only chooses whether
/// to show it, by `id`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct EmailChart {
    /// What the persona asks for it by ("money_month").
    pub id: String,
    pub title: String,
    /// The line under the title in the app, when it has one.
    pub description: String,
    /// What it shows, in words without figures, for the persona.
    pub about: String,
    pub kind: ChartKind,
    /// One per point or bar, or per row.
    pub labels: Vec<String>,
    pub series: Vec<ChartSeries>,
    /// [`ChartKind::Bars`]: series drawn as lines over the bars.
    pub lines: Vec<ChartSeries>,
    /// [`ChartKind::Bars`]: one bar per label, the series on top of each
    /// other; otherwise side by side.
    pub stacked: bool,
    /// [`ChartKind::Line`]: fill under each line.
    pub area: bool,
    /// The last label is unfinished (this week so far): drawn lighter.
    pub partial_last: bool,
    /// A named upright line at one label ("Today").
    pub marker: Option<(usize, String)>,
    /// Print every n-th label under the axis; 0 picks a step that fits.
    pub label_every: usize,
    /// Put around a value to print it: "€" before, " kg" after.
    pub prefix: String,
    pub suffix: String,
    /// [`ChartKind::Rows`]: the text beside each row ("€120 of €200").
    pub notes: Vec<String>,
}

fn digit_count(value: f64) -> i32 {
    if value == 0.0 {
        1
    } else {
        value.abs().log10().floor() as i32 + 1
    }
}

fn adaptive_step(rough: f64, correction: u32) -> f64 {
    if rough <= 0.0 {
        return 0.0;
    }
    let digits = digit_count(rough);
    let magnitude = 10f64.powi(digits);
    let scale = if digits == 1 { 0.1 } else { 0.05 };
    (((rough / magnitude) / scale - 1e-12).ceil() + f64::from(correction)) * scale * magnitude
}

/// The app's axis (`ds/charts` `nice_axis`): the start, the end and five
/// round ticks that hold `min`, `max` and zero.
pub fn nice_axis(min: f64, max: f64) -> (f64, f64, Vec<f64>) {
    const TICKS: i32 = 5;
    let (lo, hi) = (min.min(0.0), max.max(0.0));
    if hi - lo <= f64::EPSILON {
        return (0.0, 4.0, vec![0.0, 1.0, 2.0, 3.0, 4.0]);
    }
    let mut correction = 0;
    loop {
        let step = adaptive_step((hi - lo) / f64::from(TICKS - 1), correction);
        let middle = 0.0;
        let mut below = ((middle - lo) / step - 1e-9).ceil() as i32;
        let mut up = ((hi - middle) / step - 1e-9).ceil() as i32;
        let count = below + up + 1;
        if count > TICKS {
            correction += 1;
            continue;
        }
        if count < TICKS {
            if hi > 0.0 {
                up += TICKS - count;
            } else {
                below += TICKS - count;
            }
        }
        let start = middle - f64::from(below) * step;
        let end = middle + f64::from(up) * step;
        let ticks = (0..TICKS)
            .map(|i| ((start + f64::from(i) * step) * 1e9).round() / 1e9)
            .collect();
        return (start, end, ticks);
    }
}

impl EmailChart {
    /// The name the email's HTML and the attached picture share.
    pub fn cid(&self) -> String {
        format!("{}@daily-email", self.id)
    }

    /// Whether there is anything to draw.
    pub fn has_data(&self) -> bool {
        self.series
            .iter()
            .any(|s| s.values.iter().flatten().any(|v| *v != 0.0))
    }

    /// The lowest and highest level the chart reaches: of a stacked bar,
    /// its sums below and above zero.
    pub fn extent(&self) -> (f64, f64) {
        let mut lo = 0.0_f64;
        let mut hi = 0.0_f64;
        if self.kind == ChartKind::Bars && self.stacked {
            for i in 0..self.labels.len() {
                let (mut up, mut down) = (0.0, 0.0);
                for v in self
                    .series
                    .iter()
                    .filter_map(|s| s.values.get(i).copied().flatten())
                {
                    if v >= 0.0 { up += v } else { down += v }
                }
                lo = lo.min(down);
                hi = hi.max(up);
            }
        } else {
            for v in self.series.iter().flat_map(|s| s.values.iter().flatten()) {
                lo = lo.min(*v);
                hi = hi.max(*v);
            }
        }
        for v in self.lines.iter().flat_map(|s| s.values.iter().flatten()) {
            lo = lo.min(*v);
            hi = hi.max(*v);
        }
        (lo, hi)
    }

    /// The y axis: start, end and ticks.
    pub fn axis(&self) -> (f64, f64, Vec<f64>) {
        let (lo, hi) = self.extent();
        nice_axis(lo, hi)
    }

    /// How many labels apart the printed ones are.
    pub fn label_step(&self) -> usize {
        if self.label_every > 0 {
            return self.label_every;
        }
        // The app's `label_step`: six long labels across, or twelve short.
        let long = self.labels.iter().any(|l| l.chars().count() > 4);
        self.labels.len().div_ceil(if long { 6 } else { 12 }).max(1)
    }

    /// A value as the chart prints it: whole with thousands commas, or
    /// with one decimal when it is small and not whole.
    pub fn print(&self, value: f64) -> String {
        let sign = if value < -0.04 { "-" } else { "" };
        let size = value.abs();
        let body = if size < 100.0 && (size - size.round()).abs() > 0.04 {
            format!("{size:.1}")
        } else {
            let digits = (size.round() as u64).to_string();
            let mut out = String::new();
            for (i, c) in digits.chars().enumerate() {
                if i > 0 && (digits.len() - i).is_multiple_of(3) {
                    out.push(',');
                }
                out.push(c);
            }
            out
        };
        format!("{sign}{}{body}{}", self.prefix, self.suffix)
    }
}

/// How a callout is coloured.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum CalloutTone {
    #[default]
    Plain,
    Good,
    Warn,
}

/// A figure with its name ("Left this month", "€412").
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct EmailStat {
    pub label: String,
    pub value: String,
}

/// One piece of the daily email. The persona lays the email out as a list
/// of these, in any order and number; the app draws each.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EmailBlock {
    /// A section's headline, with an optional small line above it.
    Heading {
        text: String,
        #[serde(default)]
        kicker: String,
    },
    /// A paragraph.
    Text { text: String },
    /// Two to four figures side by side.
    Stats { items: Vec<EmailStat> },
    /// Bullet points.
    List { items: Vec<String> },
    /// A boxed line that stands out.
    Callout {
        text: String,
        #[serde(default)]
        tone: CalloutTone,
    },
    /// A large quoted line.
    Quote { text: String },
    /// One of the day's charts, by its id.
    Chart { id: String },
    /// A line between sections.
    Divider,
}

/// The daily email as the persona laid it out.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct EmailLayout {
    pub subject: String,
    /// The headline in the dark band at the top.
    pub headline: String,
    /// The line under the headline.
    #[serde(default)]
    pub tagline: String,
    pub blocks: Vec<EmailBlock>,
}

/// What the other apps tell the daily email on `date`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EmailNews {
    pub moves: MoveNews,
    /// Learn's part of the state.
    pub learn: Vec<StateTopic>,
    /// Their charts, after Money's.
    pub charts: Vec<EmailChart>,
}
