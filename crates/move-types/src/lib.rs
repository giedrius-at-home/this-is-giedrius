//! Move: what the owner eats, lifts and measures. Plain data, as the UI
//! sends and reads it. Dates are local `YYYY-MM-DD` text.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// What the weight of a set means.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Load {
    /// Weight lifted or hung on: more is harder.
    #[default]
    Weight,
    /// Help from a machine or a band: less is harder.
    Assist,
    /// Body weight only.
    Body,
    /// Held or kept up for a time (a plank, a run), not counted in
    /// repetitions; kilograms carried with it, if any, are extra.
    Time,
}

/// Words in a name that say an exercise goes by time.
const TIMED_WORDS: [&str; 24] = [
    "plank",
    "planks",
    "hold",
    "holds",
    "run",
    "running",
    "jog",
    "jogging",
    "treadmill",
    "bike",
    "biking",
    "cycling",
    "elliptical",
    "crosstrainer",
    "walk",
    "walking",
    "swim",
    "swimming",
    "stretch",
    "stretching",
    "skipping",
    "stairmaster",
    "yoga",
    "cardio",
];

impl Load {
    pub const ALL: [Self; 4] = [Self::Weight, Self::Assist, Self::Body, Self::Time];

    pub fn id(self) -> &'static str {
        match self {
            Self::Weight => "weight",
            Self::Assist => "assist",
            Self::Body => "body",
            Self::Time => "time",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Weight => "kg lifted",
            Self::Assist => "kg help",
            Self::Body => "Body weight",
            Self::Time => "Time",
        }
    }

    /// What an exercise never done before most likely counts as, by its
    /// name: "Side plank" goes by time.
    pub fn guess(name: &str) -> Self {
        let name = name.trim().to_lowercase();
        let timed = name
            .split(|c: char| !c.is_alphanumeric())
            .any(|word| TIMED_WORDS.contains(&word))
            || ["wall sit", "l-sit", "jump rope", "rowing machine"]
                .iter()
                .any(|phrase| name.contains(phrase))
            || name.ends_with("hang");
        // "Walking lunges" are counted.
        if timed && !name.contains("lunge") {
            Self::Time
        } else {
            Self::Weight
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|l| l.id() == id)
    }
}

/// One set: so many repetitions with so much weight (or help), or so long
/// with [`Load::Time`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Set {
    /// 0 with [`Load::Time`].
    #[serde(default)]
    pub reps: u32,
    /// Kilograms; 0 with [`Load::Body`].
    #[serde(default)]
    pub kg: f64,
    /// How long, in seconds, with [`Load::Time`]; 0 with the others.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub secs: u32,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

impl Set {
    pub fn of(reps: u32, kg: f64) -> Self {
        Self { reps, kg, secs: 0 }
    }

    pub fn timed(secs: u32) -> Self {
        Self {
            secs,
            ..Self::default()
        }
    }

    /// The repetitions or the time: "8", "45 s".
    fn count_text(&self, load: Load) -> String {
        match load {
            Load::Time => time_text(self.secs),
            _ => self.reps.to_string(),
        }
    }
}

/// "45 s", "1 min 30 s", "30 min".
pub fn time_text(secs: u32) -> String {
    match (secs / 60, secs % 60) {
        (0, s) => format!("{s} s"),
        (m, 0) => format!("{m} min"),
        (m, s) => format!("{m} min {s} s"),
    }
}

/// An exercise done in a workout, as the owner typed it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Exercise {
    /// Empty for a new one.
    #[serde(default)]
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub load: Load,
    pub sets: Vec<Set>,
    #[serde(default)]
    pub note: String,
}

/// "3 × 8 @ 40 kg help", "3 × 45 s", or each set when they differ.
pub fn sets_text(load: Load, sets: &[Set]) -> String {
    if sets.is_empty() {
        return "No sets".into();
    }
    let with = |kg: f64| match load {
        Load::Body => String::new(),
        Load::Time if kg == 0.0 => String::new(),
        Load::Weight | Load::Time => format!(" @ {} kg", number(kg)),
        Load::Assist => format!(" @ {} kg help", number(kg)),
    };
    if sets.iter().all(|s| *s == sets[0]) {
        let count = sets[0].count_text(load);
        // One run is "30 min", not "1 × 30 min".
        let times = match (load, sets.len()) {
            (Load::Time, 1) => String::new(),
            (_, n) => format!("{n} × "),
        };
        return format!("{times}{count}{}", with(sets[0].kg));
    }
    if sets.iter().all(|s| s.kg == sets[0].kg) {
        let reps: Vec<String> = sets.iter().map(|s| s.count_text(load)).collect();
        return format!("{}{}", reps.join(", "), with(sets[0].kg));
    }
    sets.iter()
        .map(|s| match load {
            Load::Body => s.reps.to_string(),
            Load::Time => format!("{}{}", s.count_text(load), with(s.kg)),
            _ => format!("{}×{}", s.reps, number(s.kg)),
        })
        .collect::<Vec<_>>()
        .join(", ")
        + match load {
            Load::Weight => " kg",
            Load::Assist => " kg help",
            Load::Body | Load::Time => "",
        }
}

/// A number without a trailing ".0", at most two decimals.
pub fn number(value: f64) -> String {
    let text = format!("{value:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text.is_empty() || text == "-" || text == "-0" {
        "0".into()
    } else {
        text.into()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Workout {
    pub id: String,
    pub date: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub note: String,
    pub exercises: Vec<Exercise>,
}

/// Adds an exercise to the day's workout (made when the day has none).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ExerciseDraft {
    pub date: String,
    pub exercise: Exercise,
    /// The kind of session; names the day's workout while it has no name.
    #[serde(default)]
    pub kind: String,
}

/// The owner's answers to the gym questions, in their own words.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct SessionAnswers {
    pub date: String,
    /// What kind of session: "Pull", "Legs", or the owner's own word.
    #[serde(default)]
    pub kind: String,
    /// What was done: "pull ups 3x8 with 40 kg help, then curls 3x12 at 12.5".
    #[serde(default)]
    pub did: String,
    /// How it went.
    #[serde(default)]
    pub went: String,
}

/// A session logged by ticking exercises, each with its sets: nothing is
/// left to read.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct QuickSession {
    pub date: String,
    #[serde(default)]
    pub kind: String,
    /// How it went.
    #[serde(default)]
    pub went: String,
    #[serde(default)]
    pub exercises: Vec<Exercise>,
}

/// The kinds of session offered before the owner's own.
pub const SESSION_KINDS: [&str; 7] = [
    "Push",
    "Pull",
    "Legs",
    "Upper body",
    "Lower body",
    "Full body",
    "Cardio",
];

/// An exercise the owner has done before, with what they did last time.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct KnownExercise {
    pub name: String,
    pub load: Load,
    pub last_date: String,
    pub last_sets: Vec<Set>,
    pub times: u32,
}

/// One day an exercise was done: its best set and the work in total.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ExerciseDay {
    pub date: String,
    pub load: Load,
    pub sets: Vec<Set>,
    /// Heaviest weight (or least help) of the day.
    pub best_kg: f64,
    pub reps: u32,
    /// The longest set, in seconds, of an exercise that goes by time.
    #[serde(default)]
    pub best_secs: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Food {
    /// Empty for a new one.
    #[serde(default)]
    pub id: String,
    pub date: String,
    /// "Breakfast", "Lunch", "Dinner", "Snack", or the owner's own word.
    #[serde(default)]
    pub meal: String,
    /// The food itself ("Chocolate", "Chicken curry"). While an entry
    /// waits to be cut it is the whole line as the owner typed it.
    pub name: String,
    /// Alcohol, in standard drinks (one is about 10 g of alcohol: a small
    /// beer, a small glass of wine, a shot). Left empty, it is estimated
    /// when the entry is sorted.
    #[serde(default)]
    pub drinks: Option<f64>,
    /// The kinds of food in it, by [`FOOD_KINDS`] key. `None` until it is
    /// sorted (by the model, or by the owner); empty when none apply.
    #[serde(default)]
    pub kinds: Option<Vec<String>>,
    /// How much, as the owner wrote it: the 9 of "9 g of chocolate".
    /// `None` when no amount was written.
    #[serde(default)]
    pub amount: Option<f64>,
    /// A [`FOOD_UNITS`] key; empty without an amount.
    #[serde(default)]
    pub unit: String,
    /// What that amount weighs in grams (a millilitre counts as a gram;
    /// two eggs are about 120); without an amount, what a usual portion of
    /// it was estimated to weigh. `None` when nothing says.
    #[serde(default)]
    pub grams: Option<f64>,
    /// The dish it is part of ("Chicken curry with rice"), the same on
    /// each of its foods; empty for a food on its own.
    #[serde(default)]
    pub dish: String,
    /// Standard portions it counts as, all its kinds together. Worked out
    /// by the server; not read when saving.
    #[serde(default)]
    pub portions: f64,
    /// The product it is, when the owner looked it up: what it gives then
    /// comes from the pack, not from its kinds.
    #[serde(default)]
    pub product: Option<Product>,
    /// The kilocalories in it, by its product and its weight. Worked out
    /// by the server; `None` without a product or a weight.
    #[serde(default)]
    pub kcal: Option<f64>,
    /// The kilocalories the day counts for it when no pack says: those of
    /// the standard portions of its kinds. Worked out by the server;
    /// `None` with [`Food::kcal`], and until it is sorted.
    #[serde(default)]
    pub kcal_about: Option<f64>,
    /// Its energy and nutrients as the day counts them. Worked out by the
    /// server; `None` until it is sorted.
    #[serde(default)]
    pub gives: Option<DayGives>,
}

/// A product from a food database, with what 100 g (or 100 ml) of it
/// gives by its pack. A figure the database does not have is `None`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Product {
    /// Where it is from, by [`PRODUCT_SOURCES`] key.
    pub source: String,
    /// Its code there (the barcode).
    pub code: String,
    pub name: String,
    #[serde(default)]
    pub brand: String,
    #[serde(default)]
    pub kcal: Option<f64>,
    #[serde(default)]
    pub protein: Option<f64>,
    #[serde(default)]
    pub carbs: Option<f64>,
    #[serde(default)]
    pub fat: Option<f64>,
    #[serde(default)]
    pub fibre: Option<f64>,
    /// What one serving weighs in grams, when the pack says.
    #[serde(default)]
    pub serving_g: Option<f64>,
    /// What the whole pack weighs in grams, when the database says: a
    /// ready meal eaten whole weighs this.
    #[serde(default)]
    pub pack_g: Option<f64>,
    /// The shops the database says sell it ("Lidl, Aldi"); empty when it
    /// names none.
    #[serde(default)]
    pub shops: String,
}

/// The food databases a product can be from: key and name.
/// "web" is not a database: figures a model looked up on the web, or
/// estimated, for a food no database had.
pub const PRODUCT_SOURCES: [(&str, &str); 3] = [
    ("nevo", "NEVO"),
    ("off", "Open Food Facts"),
    ("web", "Web estimate"),
];

pub fn product_source_label(key: &str) -> &'static str {
    PRODUCT_SOURCES
        .iter()
        .find(|(k, _)| *k == key)
        .map_or("", |(_, label)| label)
}

/// The units an amount is written in: key, one, several.
pub const FOOD_UNITS: [(&str, &str, &str); 10] = [
    ("g", "g", "g"),
    ("ml", "ml", "ml"),
    ("piece", "piece", "pieces"),
    ("slice", "slice", "slices"),
    ("cup", "cup", "cups"),
    ("glass", "glass", "glasses"),
    // A tablespoon, and the small one: a third of it.
    ("spoon", "spoon", "spoons"),
    ("teaspoon", "teaspoon", "teaspoons"),
    ("portion", "portion", "portions"),
    // A whole pack as it is sold: a ready meal, a tub, a bag.
    ("pack", "pack", "packs"),
];

/// "9 g", "500 ml", "2×", "2 slices"; `None` without an amount.
pub fn amount_text(amount: Option<f64>, unit: &str) -> Option<String> {
    let amount = amount.filter(|a| *a > 0.0)?;
    Some(match unit {
        "piece" | "" => format!("{}×", number(amount)),
        unit => {
            let (_, one, several) = FOOD_UNITS.iter().find(|(key, _, _)| *key == unit)?;
            format!(
                "{} {}",
                number(amount),
                if amount == 1.0 { one } else { several }
            )
        }
    })
}

/// `amount` of `unit` in one of [`FOOD_UNITS`]: kilograms become grams,
/// litres millilitres, and a unit that is not known is no amount at all.
pub fn in_unit(amount: f64, unit: &str) -> Option<(f64, &'static str)> {
    let unit = unit.trim().trim_end_matches('.').to_lowercase();
    let (times, key) = match unit.as_str() {
        "g" | "gr" | "gram" | "grams" => (1.0, "g"),
        "kg" | "kilo" | "kilogram" | "kilograms" => (1000.0, "g"),
        "ml" | "milliliter" | "millilitre" => (1.0, "ml"),
        "cl" => (10.0, "ml"),
        "dl" => (100.0, "ml"),
        "l" | "liter" | "litre" | "liters" | "litres" => (1000.0, "ml"),
        "piece" | "pieces" | "pc" | "pcs" | "x" | "×" | "stuk" | "stuks" => (1.0, "piece"),
        "slice" | "slices" | "snee" | "sneetje" | "sneetjes" | "plak" | "plakken" | "plakje"
        | "plakjes" => (1.0, "slice"),
        "cup" | "cups" | "mug" | "mugs" | "kop" | "kopje" | "kopjes" | "mok" | "beker" => {
            (1.0, "cup")
        }
        "glass" | "glasses" | "glas" | "glazen" => (1.0, "glass"),
        "spoon" | "spoons" | "tbsp" | "tablespoon" | "tablespoons" | "el" | "eetlepel"
        | "eetlepels" => (1.0, "spoon"),
        "tsp" | "teaspoon" | "teaspoons" | "tl" | "theelepel" | "theelepels" => (1.0, "teaspoon"),
        "portion" | "portions" | "serving" | "servings" | "bowl" | "bowls" | "plate" | "plates"
        | "portie" | "porties" | "kom" | "bord" | "handful" | "handfuls" | "handje" => {
            (1.0, "portion")
        }
        "pack" | "packs" | "package" | "packages" | "packet" | "packets" | "pak" | "verpakking" => {
            (1.0, "pack")
        }
        _ => return None,
    };
    let amount = amount * times;
    (amount.is_finite() && amount > 0.0 && amount <= 10_000.0)
        .then_some(((amount * 100.0).round() / 100.0, key))
        .filter(|(amount, _)| *amount > 0.0)
}

/// An amount as it is written in one field: "9 g", "9g", "1,5 kg",
/// "2 slices", "1/2" or "½", and a bare "2" (or "2×") for two pieces.
/// `None` when the field is empty; an error says how to write it.
pub fn amount_from(text: &str) -> Result<Option<(f64, &'static str)>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    // "½" is "1/2", and "1½" is "1 1/2".
    let plain = [("½", " 1/2"), ("¼", " 1/4"), ("¾", " 3/4")]
        .iter()
        .fold(text.to_owned(), |t, (sign, spelled)| {
            t.replace(sign, spelled)
        });
    let plain = plain.trim();
    let digits = plain
        .find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | ',' | '/' | ' ')))
        .unwrap_or(plain.len());
    let (number, unit) = plain.split_at(digits);
    let unit = unit.trim();
    quantity(number)
        .and_then(|amount| in_unit(amount, if unit.is_empty() { "piece" } else { unit }))
        .map(Some)
        .ok_or_else(|| {
            format!("\"{text}\" is not an amount. Write it like 9 g, 250 ml, 2 or 2 slices.")
        })
}

/// "1.5", "1,5", "1/2" or "1 1/2" as a number.
fn quantity(text: &str) -> Option<f64> {
    let one = |part: &str| match part.split_once('/') {
        Some((over, under)) => {
            let (over, under) = (over.parse::<f64>().ok()?, under.parse::<f64>().ok()?);
            (under > 0.0).then(|| over / under)
        }
        None => part.replace(',', ".").parse::<f64>().ok(),
    };
    match text.split_whitespace().collect::<Vec<_>>().as_slice() {
        [number] => one(number),
        [whole, part] if part.contains('/') && !whole.contains('/') => {
            Some(one(whole)? + one(part)?)
        }
        _ => None,
    }
}

/// The kinds of food an entry is sorted into: key, label, and the group it
/// shows under ([`FOOD_GROUPS`]). An entry can be several at once.
pub const FOOD_KINDS: [(&str, &str, &str); 27] = [
    ("vegetables", "Vegetables", "plants"),
    ("fruit", "Fruit", "plants"),
    ("legumes", "Beans and lentils", "plants"),
    ("nuts", "Nuts and seeds", "plants"),
    ("fish", "Fish and seafood", "protein"),
    ("poultry", "Poultry", "protein"),
    ("red_meat", "Red meat", "protein"),
    ("eggs", "Eggs", "protein"),
    ("dairy", "Dairy", "protein"),
    ("cheese", "Cheese", "protein"),
    ("plant_protein", "Tofu and meat substitutes", "protein"),
    ("protein_supplement", "Protein shakes and bars", "protein"),
    ("whole_grains", "Whole grains", "starches"),
    ("refined_grains", "White bread, pasta and rice", "starches"),
    ("potatoes", "Potatoes", "starches"),
    ("oils", "Oil and butter", "fats"),
    ("sauces", "Sauces and spreads", "fats"),
    ("sweets", "Sweets and desserts", "treats"),
    ("fried", "Fried and fast food", "treats"),
    ("snacks", "Salty snacks", "treats"),
    ("processed_meat", "Processed meat", "treats"),
    ("sugary_drinks", "Sugary drinks", "treats"),
    ("alcohol", "Alcohol", "treats"),
    ("water", "Water", "drinks"),
    ("coffee_tea", "Coffee and tea", "drinks"),
    ("juice", "Fruit juice", "drinks"),
    ("diet_drinks", "Sugar-free drinks", "drinks"),
];

/// The groups of [`FOOD_KINDS`], in the order shown: key, label.
pub const FOOD_GROUPS: [(&str, &str); 6] = [
    ("plants", "Plants"),
    ("protein", "Protein"),
    ("starches", "Starches"),
    ("fats", "Fats and sauces"),
    ("treats", "Treats and processed"),
    ("drinks", "Drinks"),
];

/// The label of a [`FOOD_KINDS`] key (the key itself when unknown).
pub fn food_kind_label(key: &str) -> &str {
    FOOD_KINDS
        .iter()
        .find(|(k, _, _)| *k == key)
        .map_or(key, |(_, label, _)| label)
}

/// The [`FOOD_GROUPS`] key a kind shows under (empty when unknown).
pub fn food_kind_group(key: &str) -> &'static str {
    FOOD_KINDS
        .iter()
        .find(|(k, _, _)| *k == key)
        .map_or("", |(_, _, group)| group)
}

/// How often one kind of food was eaten.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct FoodTrend {
    /// A [`FOOD_KINDS`] key.
    pub kind: String,
    /// Days it was eaten on, of the last 14.
    pub days: u32,
    /// The same for the 14 days before those.
    pub before: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct FoodDay {
    pub date: String,
    pub entries: Vec<Food>,
    /// Standard drinks of alcohol on the day.
    pub drinks: f64,
    /// Foods eaten before, newest first, to log again with one tap.
    pub known: Vec<Food>,
    /// Dishes eaten before (several foods on one plate), newest first, to
    /// log again whole.
    #[serde(default)]
    pub dishes: Vec<Dish>,
    /// The sources of the figures, named as each asks to be named.
    #[serde(default)]
    pub credits: Vec<String>,
    /// The last 14 days, oldest first: the kinds eaten on each, and whether
    /// anything was logged at all.
    pub history: Vec<FoodHistoryDay>,
    /// Days with anything logged in the 14 days before `history`.
    pub logged_before: u32,
    /// Every kind eaten in the last 28 days, in [`FOOD_KINDS`] order.
    pub trends: Vec<FoodTrend>,
    /// Entries (of any day) still waiting to be sorted.
    pub unsorted: u32,
    /// The day's score, with what earned and lost it; `None` with nothing
    /// sorted on the day.
    #[serde(default)]
    pub score: Option<DayScore>,
    /// What the day is made of: standard portions of each kind eaten, in
    /// [`FOOD_KINDS`] order.
    #[serde(default)]
    pub mix: Vec<KindPortion>,
    /// Where the day's energy comes from; `None` when the food gives none.
    #[serde(default)]
    pub shares: Option<EnergyShares>,
    /// The foods of the last 14 days, the most eaten first.
    #[serde(default)]
    pub foods: Vec<FoodTotal>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct FoodHistoryDay {
    pub date: String,
    pub logged: bool,
    pub kinds: Vec<String>,
    /// Standard portions of each of `kinds`, in their order.
    #[serde(default)]
    pub portions: Vec<f64>,
    /// The day's score ([`DayScore::score`]); `None` with nothing sorted.
    #[serde(default)]
    pub score: Option<u32>,
    /// What the day's food gives; `None` with nothing sorted.
    #[serde(default)]
    pub gives: Option<DayGives>,
}

/// What a food, or all of a day, gives: as far as the log tells.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DayGives {
    pub kcal: f64,
    pub protein: f64,
    pub carbs: f64,
    pub fat: f64,
    pub fibre: f64,
}

/// Several foods eaten as one plate, as they were last logged.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Dish {
    pub name: String,
    pub items: Vec<Food>,
}

/// A day's food as a score of 0 to 100 (`move_core::nutrition::day_score`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DayScore {
    pub score: u32,
    pub parts: Vec<ScorePart>,
}

/// One part of a score: what it could give and what it gave.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ScorePart {
    pub key: String,
    pub label: String,
    pub points: f64,
    pub max: f64,
    /// What was eaten against the aim ("1.5 of 2 portions").
    pub detail: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct KindPortion {
    /// A [`FOOD_KINDS`] key.
    pub kind: String,
    pub portions: f64,
}

/// Where the energy of some food comes from, in percent of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct EnergyShares {
    pub protein: f64,
    pub carbs: f64,
    pub fat: f64,
    pub alcohol: f64,
}

/// One food over some days.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct FoodTotal {
    pub name: String,
    pub kinds: Vec<String>,
    /// Times it was logged.
    pub times: u32,
    /// The grams of the times an amount was written; `None` when never.
    pub grams: Option<f64>,
    pub portions: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Measurement {
    #[serde(default)]
    pub id: String,
    pub date: String,
    /// "Weight", "Waist", "Chest"… or the owner's own.
    pub kind: String,
    pub value: f64,
    /// "kg", "cm", "%".
    pub unit: String,
    /// "manual", "scan" or "watch".
    #[serde(default)]
    pub source: String,
    /// What the other sources measured that day, in [`SOURCES`] order.
    /// This one is the day's value: the first source that has one.
    #[serde(default)]
    pub also: Vec<OtherSource>,
}

/// The same kind on the same day from another source.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct OtherSource {
    pub source: String,
    pub value: f64,
}

/// Where a measurement comes from, the most trusted first: when a day has
/// several, the first of these is the day's value and the rest are kept
/// beside it. Key and what the screens call it.
pub const SOURCES: [(&str, &str); 3] =
    [("manual", "by hand"), ("scan", "scan"), ("watch", "watch")];

/// What the screens call a source (the key itself when unknown).
pub fn source_label(source: &str) -> &str {
    SOURCES
        .iter()
        .find(|(key, _)| *key == source)
        .map_or(source, |(_, label)| label)
}

/// The measurement kinds offered before the owner adds their own.
pub const KINDS: [(&str, &str); 8] = [
    ("Weight", "kg"),
    ("Waist", "cm"),
    ("Chest", "cm"),
    ("Hips", "cm"),
    ("Shoulders", "cm"),
    ("Arm", "cm"),
    ("Thigh", "cm"),
    ("Neck", "cm"),
];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Photo {
    pub id: String,
    pub date: String,
    /// "Front", "Side", "Back" or "Scan".
    pub pose: String,
}

/// A picture as the UI sends it: base64 of a JPEG or PNG.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Picture {
    pub mime: String,
    pub data: String,
}

/// A body composition scan (InBody and the like). Every figure is optional:
/// the reader fills what it finds and the owner corrects the rest.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Scan {
    #[serde(default)]
    pub id: String,
    pub date: String,
    #[serde(default)]
    pub device: String,
    /// Figures by [`SCAN_FIELDS`] key.
    pub values: BTreeMap<String, f64>,
    /// The scan sheet's picture, when kept.
    #[serde(default)]
    pub photo_id: Option<String>,
}

/// The scan figures: key, label, unit. The first seven show in the table.
pub const SCAN_FIELDS: [(&str, &str, &str); 24] = [
    ("weight", "Weight", "kg"),
    ("muscle", "Skeletal muscle", "kg"),
    ("fat", "Body fat mass", "kg"),
    ("fat_percent", "Body fat", "%"),
    ("bmi", "BMI", ""),
    ("visceral_fat", "Visceral fat area", "cm²"),
    ("score", "Score", ""),
    ("water", "Total body water", "L"),
    ("protein", "Protein", "kg"),
    ("minerals", "Minerals", "kg"),
    ("fat_free", "Fat free mass", "kg"),
    ("bmr", "Basal metabolic rate", "kcal"),
    ("waist_hip", "Waist-hip ratio", ""),
    ("ecw_ratio", "ECW ratio", ""),
    ("phase_angle", "Phase angle", "°"),
    ("target_weight", "Target weight", "kg"),
    ("lean_right_arm", "Lean right arm", "kg"),
    ("lean_left_arm", "Lean left arm", "kg"),
    ("lean_trunk", "Lean trunk", "kg"),
    ("lean_right_leg", "Lean right leg", "kg"),
    ("lean_left_leg", "Lean left leg", "kg"),
    ("fat_trunk", "Fat trunk", "kg"),
    ("fat_arms", "Fat arms (each)", "kg"),
    ("fat_legs", "Fat legs (each)", "kg"),
];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Body {
    /// Newest first.
    pub measurements: Vec<Measurement>,
    /// Every kind in use or offered, with its unit.
    pub kinds: Vec<(String, String)>,
    pub photos: Vec<Photo>,
    pub scans: Vec<Scan>,
}

/// Several measurements taken on one day.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct MeasurementsDraft {
    pub date: String,
    /// (kind, unit, value).
    pub values: Vec<(String, String, f64)>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Settings {
    /// IANA name; decides what "today" is for reminders.
    pub timezone: String,
    pub sessions_per_week: u32,
    /// Planned gym days, 1 = Monday … 7 = Sunday. Empty: any day.
    pub gym_days: Vec<u8>,
    /// The most standard drinks of alcohol a week.
    #[serde(default)]
    pub drinks_limit: Option<f64>,
    pub reminder: bool,
    /// Remind after this many days without a workout.
    pub reminder_after_days: u32,
    /// Local hour (0–23) the reminder goes out.
    pub reminder_hour: u8,
    /// The Mistral model that reads scan sheets.
    pub scan_model: String,
    /// The Mistral model that reads what the owner types: it sorts food
    /// into kinds and turns a described gym session into exercises.
    #[serde(default = "default_text_model")]
    pub text_model: String,
    /// Send the week's overview on Telegram, from the bot of the persona
    /// who speaks Money's daily brief.
    #[serde(default)]
    pub newsletter: bool,
    /// The day it goes out, 1 = Monday … 7 = Sunday.
    #[serde(default = "default_newsletter_day")]
    pub newsletter_day: u8,
    /// Local hour (0–23) it goes out.
    #[serde(default = "default_newsletter_hour")]
    pub newsletter_hour: u8,
    /// What the food targets are worked out from, with the weight and the
    /// scans of Body. Each is optional: the targets say what they miss.
    #[serde(default)]
    pub sex: Option<Sex>,
    #[serde(default)]
    pub birth_year: Option<u32>,
    #[serde(default)]
    pub height_cm: Option<f64>,
    /// What the owner is after; the food targets follow it.
    #[serde(default)]
    pub goal: BodyGoal,
    /// Remind once a week to measure: weight and body composition on the
    /// watch, the waist, and a body scan when one is due.
    #[serde(default)]
    pub measure_reminder: bool,
    /// The day to measure on, 1 = Monday … 7 = Sunday.
    #[serde(default = "default_measure_day")]
    pub measure_day: u8,
    /// Local hour (0–23) the measuring reminder goes out; early, since
    /// the watch measures best before eating.
    #[serde(default = "default_measure_hour")]
    pub measure_hour: u8,
    /// Forecast the weight four weeks on, with the time-series model
    /// where it does better than the fitted line.
    #[serde(default)]
    pub forecast: bool,
    /// A body scan (InBody and the like) is due after this many weeks.
    #[serde(default = "default_scan_weeks")]
    pub scan_every_weeks: u32,
}

fn default_measure_day() -> u8 {
    6
}

fn default_measure_hour() -> u8 {
    8
}

fn default_scan_weeks() -> u32 {
    6
}

fn default_newsletter_day() -> u8 {
    7
}

fn default_newsletter_hour() -> u8 {
    18
}

fn default_text_model() -> String {
    "mistral-small-latest".into()
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            timezone: "Europe/Amsterdam".into(),
            sessions_per_week: 3,
            gym_days: Vec::new(),
            drinks_limit: None,
            reminder: true,
            reminder_after_days: 2,
            reminder_hour: 17,
            scan_model: "mistral-small-latest".into(),
            text_model: default_text_model(),
            sex: None,
            birth_year: None,
            height_cm: None,
            goal: BodyGoal::default(),
            newsletter: false,
            newsletter_day: default_newsletter_day(),
            newsletter_hour: default_newsletter_hour(),
            forecast: false,
            measure_reminder: false,
            measure_day: default_measure_day(),
            measure_hour: default_measure_hour(),
            scan_every_weeks: default_scan_weeks(),
        }
    }
}

/// The sex the resting energy equation is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Sex {
    Female,
    Male,
}

impl Sex {
    pub const ALL: [Self; 2] = [Self::Female, Self::Male];

    pub fn id(self) -> &'static str {
        match self {
            Self::Female => "female",
            Self::Male => "male",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Female => "Female",
            Self::Male => "Male",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.id() == id)
    }
}

/// What the owner wants of their body. Energy, protein and how strict the
/// treats are follow from it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum BodyGoal {
    LoseFat,
    #[default]
    Maintain,
    BuildMuscle,
}

impl BodyGoal {
    pub const ALL: [Self; 3] = [Self::LoseFat, Self::Maintain, Self::BuildMuscle];

    pub fn id(self) -> &'static str {
        match self {
            Self::LoseFat => "lose_fat",
            Self::Maintain => "maintain",
            Self::BuildMuscle => "build_muscle",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::LoseFat => "Lose fat",
            Self::Maintain => "Stay as I am",
            Self::BuildMuscle => "Build muscle",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|g| g.id() == id)
    }
}

/// How much of something the owner needs, in a word.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Low,
    Medium,
    High,
}

impl Level {
    pub fn label(self) -> &'static str {
        match self {
            Self::Low => "Low",
            Self::Medium => "Medium",
            Self::High => "High",
        }
    }
}

/// Whether something is where it should be.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    OnTrack,
    Close,
    Off,
}

impl Verdict {
    pub fn label(self) -> &'static str {
        match self {
            Self::OnTrack => "On track",
            Self::Close => "Close",
            Self::Off => "Off track",
        }
    }
}

/// The energy the owner spends in a day and should eat for their goal.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Energy {
    /// The weight the figures are worked out from, and its day.
    pub weight_kg: f64,
    pub weight_date: String,
    /// Kilocalories a day at rest.
    pub resting: f64,
    /// The equation, and what it was fed ("Mifflin-St Jeor, from weight,
    /// height, age and sex").
    pub resting_from: String,
    /// Spent over resting (1.2 sitting all day … 2.4).
    pub activity: f64,
    pub activity_from: String,
    /// Kilocalories a day, all told.
    pub spent: f64,
    /// Kilocalories a day to eat for the goal.
    pub target: f64,
}

/// One nutrient: how much the owner needs, and what their food gives.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct NutrientCheck {
    /// "protein", "carbs", "fat" or "fibre".
    pub key: String,
    pub label: String,
    pub level: Level,
    /// Grams a day to aim for.
    pub grams: f64,
    /// The same per kilogram of body weight.
    pub per_kg: f64,
    /// The aim in the unit the food is compared in: percent of the energy,
    /// or grams per 1000 kcal for fibre.
    pub aim: f64,
    /// What the logged food gives in that unit, estimated from a standard
    /// portion of each kind; `None` with too little logged.
    pub eaten: Option<f64>,
    pub verdict: Option<Verdict>,
    /// Why this much.
    pub why: String,
}

/// One kind of food (or alcohol) against how often it should be eaten.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct KindCheck {
    /// A [`FOOD_KINDS`] key.
    pub kind: String,
    /// More of it is better (vegetables); otherwise it is one to keep down.
    pub more: bool,
    /// Days a week it is eaten on, from the logged days of the last 14.
    /// For alcohol: standard drinks a week.
    pub per_week: f64,
    /// The days (or drinks) a week to reach, or to stay under.
    pub aim: f64,
    /// 0 to 10.
    pub score: f64,
    pub verdict: Verdict,
}

/// The weight's course against the goal.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct WeightCheck {
    /// Kilograms a week over the last four weeks (a fitted line).
    pub per_week: f64,
    /// The band to be in for the goal, kilograms a week.
    pub aim_low: f64,
    pub aim_high: f64,
    /// Weighings the line is fitted to.
    pub weighings: u32,
    pub verdict: Verdict,
}

/// Whether the owner eats over or under their target, read off the body
/// itself: what the weight did over four weeks says how much more or less
/// was eaten than was spent. No food is counted for it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct EnergyBalance {
    /// Kilocalories a day eaten, as the weight's course implies.
    pub eaten: f64,
    /// Kilocalories a day to eat for the goal ([`Energy::target`]).
    pub target: f64,
    /// `eaten` less `target`: over when positive, under when negative.
    pub over: f64,
    /// How far either way `eaten` may be, from how few weighings there
    /// are and how much a body's water moves from day to day.
    pub margin: f64,
    pub verdict: Verdict,
}

/// Where the weight is heading (`move_core::forecast`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct WeightForecast {
    /// The day it was made, and the day it is for (four weeks on).
    pub made_on: String,
    pub on: String,
    pub kg: f64,
    /// "the fitted line", or the model's name when it was the closer one.
    pub method: String,
    /// How far each was from the last two weeks' weighings when asked to
    /// forecast them, in kilograms; `None` when it could not be asked.
    pub model_miss: Option<f64>,
    pub line_miss: Option<f64>,
}

/// How a day's food is going while it is being logged. Nothing is
/// weighed, so a day is measured against the owner's own usual day (one
/// standard portion of each kind in an entry), and only becomes
/// kilocalories through what the weight says a usual day is
/// ([`EnergyBalance::eaten`]).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DayPace {
    pub date: String,
    /// The local hour the pace is taken at; 24 for a day that is over.
    pub hour: u8,
    /// Sorted entries of the day.
    pub entries: u32,
    /// What is logged so far, as a percent of a usual day. `None` until
    /// enough days are logged to know a usual day.
    pub so_far: Option<f64>,
    /// Where the day ends at this pace, as a percent of a usual day: what
    /// is logged plus what the owner usually logs after this hour. `None`
    /// until a few days were logged as they went.
    pub ends: Option<f64>,
    /// That end in kilocalories and the target, once the weight has a
    /// course; with the verdict of the end against the target.
    pub ends_kcal: Option<f64>,
    pub target: Option<f64>,
    pub verdict: Option<Verdict>,
    /// What to skip, add or swap in today's log to do better: plain
    /// sentences, the most useful first.
    pub changes: Vec<String>,
    /// How much of the day's targets the food logged so far meets, the
    /// energy first; empty until the targets can be worked out.
    #[serde(default)]
    pub met: Vec<DayMet>,
}

/// One of the day's targets and what the day's food gives of it, as far
/// as the log tells: by the pack where a food has a product and a weight,
/// by standard portions otherwise. An estimate, never a count.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DayMet {
    /// "energy", "protein", "carbs", "fat" or "fibre".
    pub key: String,
    pub label: String,
    pub eaten: f64,
    pub aim: f64,
    /// "kcal" or "g".
    pub unit: String,
}

/// The meals a day is planned around, in their order; a snack fits
/// between any two.
pub const MAIN_MEALS: [&str; 3] = ["Breakfast", "Lunch", "Dinner"];

/// Something the day still asks for: what was had of it against the aim.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Left {
    /// "protein", "fibre" or "energy", or the key of a part of the day's
    /// score ("vegetables", "fruit", "whole_grains", "extras").
    pub key: String,
    pub label: String,
    pub had: f64,
    pub aim: f64,
    /// "g", "kcal" or "portions".
    pub unit: String,
}

impl Left {
    /// What is still to get; nothing once the aim is reached.
    pub fn to_go(&self) -> f64 {
        (self.aim - self.had).max(0.0)
    }
}

/// What a food gives at the amount it is offered in: by its product's
/// pack where it has one and a weight, by a standard portion of each of
/// its kinds otherwise.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Gives {
    pub kcal: f64,
    /// Grams.
    pub protein: f64,
    pub fibre: f64,
}

/// Why a food is offered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum PickTag {
    /// What the owner mostly has at this meal.
    #[default]
    Usual,
    /// Something of the owner's own that they have not had for a while.
    Change,
    /// Not in the log: the nutritionist's idea.
    Idea,
}

/// One thing to have next: a food (or a whole dish) with its amount, ready
/// to be logged as it is.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct MealPick {
    /// The entry to save: name, amount, kinds, product, and the meal to
    /// log it under. For a dish only its name and kinds count.
    pub food: Food,
    /// A whole dish of the owner's, logged again with every food of it.
    #[serde(default)]
    pub dish: bool,
    /// It is drunk, not eaten.
    #[serde(default)]
    pub drink: bool,
    pub gives: Gives,
    pub tag: PickTag,
    /// A few words on why ("Your usual", "Not since Fri 27 Nov", or the
    /// nutritionist's).
    pub why: String,
}

/// The same food again and again at one meal.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct MealHabit {
    pub name: String,
    /// The times it was had, of the last `of` times the meal was logged.
    pub times: u32,
    pub of: u32,
}

/// What to have next on a day that is still going: the meal the clock and
/// the owner's own habits say comes next, what the day still asks for,
/// and foods of the owner's own that give it. Every figure is worked out
/// by fixed formulas (`move_core::coach`); no model has a part in it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct NextMeal {
    pub date: String,
    pub hour: u8,
    /// "Breakfast", "Lunch", "Dinner" or "Snack".
    pub meal: String,
    /// The hour the owner usually has (logs) that meal at; `None` for a
    /// snack.
    pub around: Option<u8>,
    /// The main meal after this one and its hour, when one is still to come.
    pub then: Option<(String, u8)>,
    /// Protein, fibre and energy in grams and kilocalories (only with a
    /// target to hold them against), then the parts of the day's score
    /// that are still short.
    pub left: Vec<Left>,
    /// The share of what is left that this meal should carry: grams of
    /// protein and kilocalories. `None` without targets.
    pub aim_protein: Option<f64>,
    pub aim_kcal: Option<f64>,
    /// The kinds the last two weeks are short of ([`KindCheck`]s off their
    /// aim), as [`FOOD_KINDS`] keys.
    pub week_short: Vec<String>,
    /// The food the owner keeps having at this meal, when they do.
    pub habit: Option<MealHabit>,
    /// The day's meals are logged (or their time has passed) and little
    /// protein is left: nothing more to eat is offered.
    #[serde(default)]
    pub done: bool,
    /// From the owner's own log, the best first; the drinks among them
    /// marked.
    pub picks: Vec<MealPick>,
}

/// The nutritionist's part (a language model): a sentence on what matters
/// at this meal, and a few foods that are not in the log. The model
/// names the foods and says why; what they give is worked out here.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct MealAdvice {
    /// Empty when the model gave none that could be used.
    pub note: String,
    pub picks: Vec<MealPick>,
}

/// What the owner should eat for their goal, and how what they log
/// compares. Every number is worked out by fixed formulas and tables
/// (`move_core::nutrition`); no model estimates any of it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Nutrition {
    pub date: String,
    pub goal: BodyGoal,
    /// What the targets cannot be worked out without ("your height").
    pub missing: Vec<String>,
    pub energy: Option<Energy>,
    /// Protein, carbohydrates, fat and fibre; empty while `missing` is not.
    pub nutrients: Vec<NutrientCheck>,
    /// Days of the last 14 with sorted food.
    pub logged_days: u32,
    /// Logged days needed before the food is judged.
    pub needed_days: u32,
    /// Empty with fewer than `needed_days` logged.
    pub kinds: Vec<KindCheck>,
    /// The two weeks as a score of 0 to 100: the kinds of food, the
    /// protein and the weight's course (`move_core::nutrition::score`).
    pub score: Option<u32>,
    /// What `score` is made of.
    #[serde(default)]
    pub score_parts: Vec<ScorePart>,
    pub weight: Option<WeightCheck>,
    /// Where the weight is heading, when forecasts are on and one was
    /// made in the last week.
    #[serde(default)]
    pub forecast: Option<WeightForecast>,
    /// Over or under the target; `None` until the weight has a course
    /// (three weighings, ten days apart) and the energy can be worked out.
    #[serde(default)]
    pub balance: Option<EnergyBalance>,
    /// What to change first, most pressing first: plain sentences.
    pub advice: Vec<String>,
}

/// A day of watch data, as the phone sent it from Health Connect.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct WatchDay {
    pub date: String,
    pub steps: Option<u32>,
    pub active_kcal: Option<f64>,
    pub sleep_minutes: Option<u32>,
    pub resting_hr: Option<u32>,
    /// Kilometres moved, all day.
    #[serde(default)]
    pub distance_km: Option<f64>,
    /// Kilocalories spent in all, resting included.
    #[serde(default)]
    pub total_kcal: Option<f64>,
    /// Heart rate variability (RMSSD, milliseconds), the day's average.
    #[serde(default)]
    pub hrv_ms: Option<f64>,
    /// The night's stages in minutes, when the watch tells them apart.
    #[serde(default)]
    pub deep_minutes: Option<u32>,
    #[serde(default)]
    pub rem_minutes: Option<u32>,
    #[serde(default)]
    pub light_minutes: Option<u32>,
    #[serde(default)]
    pub awake_minutes: Option<u32>,
}

/// An exercise session the watch recorded.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct WatchSession {
    pub date: String,
    pub kind: String,
    pub minutes: u32,
    #[serde(default)]
    pub distance_km: Option<f64>,
    /// Heart rate over the session, beats a minute.
    #[serde(default)]
    pub avg_hr: Option<u32>,
    #[serde(default)]
    pub max_hr: Option<u32>,
}

/// A week (from Monday) of what the watch recorded as exercise.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct WatchWeek {
    /// The Monday.
    pub start: String,
    pub sessions: u32,
    /// Minutes by kind of exercise, the most first.
    pub kinds: Vec<(String, u32)>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Watch {
    /// Newest first.
    pub days: Vec<WatchDay>,
    /// Newest first, of the last twelve weeks.
    pub sessions: Vec<WatchSession>,
    /// The last twelve weeks, oldest first; the last is this week.
    #[serde(default)]
    pub weeks: Vec<WatchWeek>,
    /// When the phone last sent data by itself, and how many records.
    #[serde(default)]
    pub received_at: Option<String>,
    #[serde(default)]
    pub received_records: u32,
}

/// What one delivery from the phone held.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct HookReport {
    /// Records kept (steps, sleep, weights…), new or replacing the same one.
    pub records: u32,
    pub sessions: u32,
    /// Records the phone said were deleted, and were here.
    pub deleted: u32,
    /// The days whose figures were worked out again.
    pub days: u32,
}

/// The phone's own way in: whether a token exists, and the token itself
/// only in the answer that made it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct HookAccess {
    pub token_set: bool,
    #[serde(default)]
    pub token: Option<String>,
}

/// A week's gym visits against the plan.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Week {
    /// The Monday.
    pub start: String,
    pub sessions: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Today {
    pub date: String,
    /// `None` before the first workout.
    pub days_since_gym: Option<u32>,
    pub last_gym: Option<String>,
    pub week_sessions: u32,
    pub week_target: u32,
    /// Today is a planned gym day.
    pub planned_today: bool,
    /// The event without a gym that is on today: the gym plan rests.
    #[serde(default)]
    pub gym_rest: Option<String>,
    /// Weeks in a row (before this one) that met the plan. Days without a
    /// gym ask for nothing, and a week of only those is passed over.
    pub streak_weeks: u32,
    /// The last 12 weeks, oldest first; the last is this week.
    pub weeks: Vec<Week>,
    /// Entries of food and drink logged today.
    pub food_entries: u32,
    /// The kinds of food eaten today, in [`FOOD_KINDS`] order.
    pub food_kinds: Vec<String>,
    /// Standard drinks of alcohol today.
    pub drinks_today: f64,
    /// Standard drinks of alcohol since Monday, today included.
    pub drinks_week: f64,
    /// The most drinks a week the owner allows themself.
    pub drinks_limit: Option<f64>,
    pub weight: Option<Measurement>,
    /// The weight about four weeks before `weight`.
    pub weight_before: Option<Measurement>,
    pub workout: Option<Workout>,
    pub watch: Option<WatchDay>,
    /// What is due to be measured ("Weight and body composition on the
    /// watch"…); empty when all is recent.
    #[serde(default)]
    pub measure_due: Vec<String>,
    /// Today is the measuring day of the week and something is due: the
    /// day to say so out loud.
    #[serde(default)]
    pub measure_today: bool,
    /// A session the watch recorded today that is not logged: it counts
    /// as trained all the same.
    #[serde(default)]
    pub unlogged: Option<WatchSession>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(reps: u32, kg: f64) -> Set {
        Set::of(reps, kg)
    }

    #[test]
    fn a_name_tells_whether_it_goes_by_time() {
        for name in ["Side plank", "Running", "Dead hang", "Wall sit", "Bike "] {
            assert_eq!(Load::guess(name), Load::Time, "{name}");
        }
        for name in [
            "Crunches",
            "Walking lunges",
            "Hanging leg raise",
            "Rows",
            "",
        ] {
            assert_eq!(Load::guess(name), Load::Weight, "{name}");
        }
    }

    #[test]
    fn units_are_brought_to_the_ones_kept() {
        assert_eq!(in_unit(1.5, "kg"), Some((1500.0, "g")));
        assert_eq!(in_unit(33.0, "cl"), Some((330.0, "ml")));
        assert_eq!(in_unit(2.0, " Slices "), Some((2.0, "slice")));
        assert_eq!(in_unit(1.0, "tbsp"), Some((1.0, "spoon")));
        assert_eq!(in_unit(0.0, "g"), None);
        assert_eq!(in_unit(f64::NAN, "g"), None);
        assert_eq!(in_unit(2.0, "handfuls"), Some((2.0, "portion")));
        assert_eq!(in_unit(2.0, "ladles"), None);
        // A teaspoon is not a tablespoon, and a quarter stays a quarter.
        assert_eq!(in_unit(1.0, "tsp"), Some((1.0, "teaspoon")));
        assert_eq!(in_unit(0.25, "piece"), Some((0.25, "piece")));
        // As it is said in Dutch.
        assert_eq!(in_unit(2.0, "sneetjes"), Some((2.0, "slice")));
        assert_eq!(in_unit(1.0, "el"), Some((1.0, "spoon")));
        assert_eq!(in_unit(1.0, "tl"), Some((1.0, "teaspoon")));
        assert_eq!(in_unit(1.0, "glas"), Some((1.0, "glass")));
    }

    #[test]
    fn an_amount_is_read_from_one_field_and_reads_back_the_same() {
        assert_eq!(amount_from("9g"), Ok(Some((9.0, "g"))));
        assert_eq!(amount_from(" 9 g "), Ok(Some((9.0, "g"))));
        assert_eq!(amount_from("1,5 kg"), Ok(Some((1500.0, "g"))));
        assert_eq!(amount_from("0.33 l"), Ok(Some((330.0, "ml"))));
        assert_eq!(amount_from("2"), Ok(Some((2.0, "piece"))));
        assert_eq!(amount_from("2 Slices"), Ok(Some((2.0, "slice"))));
        assert_eq!(amount_from(""), Ok(None));
        assert!(amount_from("a lot").is_err());
        assert!(amount_from("2 ladles").is_err());
        assert_eq!(amount_from("1/2"), Ok(Some((0.5, "piece"))));
        assert_eq!(amount_from("½ pack"), Ok(Some((0.5, "pack"))));
        assert_eq!(amount_from("1½ slices"), Ok(Some((1.5, "slice"))));
        assert_eq!(amount_from("1 1/2 cups"), Ok(Some((1.5, "cup"))));
        assert!(amount_from("1/0").is_err());
        assert!(amount_from("1 2 g").is_err());
        assert!(amount_from("0 g").is_err());
        // What the screen shows is what the field takes back.
        for (amount, unit) in [(9.0, "g"), (2.0, "piece"), (1.0, "glass"), (1.5, "portion")] {
            let shown = amount_text(Some(amount), unit).unwrap();
            assert_eq!(amount_from(&shown), Ok(Some((amount, unit))), "{shown}");
        }
    }

    #[test]
    fn sets_read_like_the_owner_says_them() {
        assert_eq!(
            sets_text(Load::Assist, &[set(8, 40.0); 3]),
            "3 × 8 @ 40 kg help"
        );
        assert_eq!(
            sets_text(Load::Weight, &[set(5, 82.5); 2]),
            "2 × 5 @ 82.5 kg"
        );
        assert_eq!(
            sets_text(Load::Body, &[set(12, 0.0), set(10, 0.0)]),
            "12, 10"
        );
        assert_eq!(
            sets_text(Load::Weight, &[set(8, 60.0), set(6, 70.0)]),
            "8×60, 6×70 kg"
        );
        assert_eq!(
            sets_text(Load::Weight, &[set(8, 60.0), set(6, 60.0)]),
            "8, 6 @ 60 kg"
        );
        assert_eq!(sets_text(Load::Weight, &[]), "No sets");
        let held = Set::timed;
        assert_eq!(sets_text(Load::Time, &[held(45); 3]), "3 × 45 s");
        assert_eq!(sets_text(Load::Time, &[held(1800)]), "30 min");
        assert_eq!(
            sets_text(Load::Time, &[held(90), held(60)]),
            "1 min 30 s, 1 min"
        );
        let carried = |secs, kg| Set { kg, ..held(secs) };
        assert_eq!(
            sets_text(Load::Time, &[carried(40, 24.0); 2]),
            "2 × 40 s @ 24 kg"
        );
        assert_eq!(
            sets_text(Load::Time, &[carried(40, 24.0), held(60)]),
            "40 s @ 24 kg, 1 min"
        );
        assert_eq!(number(-0.0), "0");
        assert_eq!(number(100.0), "100");
    }
}
