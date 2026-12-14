//! What the owner should eat for their goal, and how what they log compares.
//!
//! Every number here comes from a published equation or a fixed table; no
//! model estimates any of it. The model's only part is the one it already
//! had: sorting an entry's words into kinds of food ([`crate::food`]).
//!
//! - Resting energy: Katch-McArdle (370 + 21.6 × fat-free kg) when a body
//!   scan gives the fat-free mass, otherwise Mifflin-St Jeor (1990).
//! - Energy spent: the watch's active calories on top of resting, with a
//!   tenth for digesting food; without a watch, an activity factor from
//!   steps and gym sessions (the FAO/WHO/UNU physical activity levels).
//! - Protein: grams per kilogram by goal and training (Morton 2018 and
//!   Helms 2014 for lifters; the 0.8 g/kg allowance with a margin
//!   otherwise). Fat: a share of the energy inside the 20–35% range, never
//!   under 0.6 g/kg. Carbohydrates: what is left. Fibre: 14 g per 1000 kcal.
//! - The kinds of food are scored the way diet quality indexes are (the
//!   Mediterranean diet screener of PREDIMED, DASH, and the component
//!   scoring of the `dietaryindex` R package): each kind has a number of
//!   days a week to reach or to stay under, and scores 0 to 10 in between.
//! - Over or under the energy target is read off the body, not the plate:
//!   the weight's four-week course times 7700 kcal a kilogram is what was
//!   eaten beyond (or short of) what was spent ([`balance`]).
//! - A day's pace is today's portions against the owner's own usual day,
//!   plus what they usually still log after this hour ([`pace`]); what to
//!   skip, add or swap comes from a fixed table ([`CHANGES`]).
//! - What the food gives is estimated from the standard portion of each
//!   kind in an entry ([`PORTIONS`]): as many portions as the amount the
//!   owner wrote weighs, or one when no amount was written ([`portions`]).
//!   It is only ever compared as a share of the energy, never as grams.
//! - A single day has a score of its own ([`day_score`]): this app's sum
//!   over the same things and the day's energy and protein against their
//!   targets, not a published index. The two weeks' score ([`score`]) is
//!   the kinds of food with the protein and the weight's course.

use move_types::{
    BodyGoal, DayMet, DayScore, Energy, EnergyBalance, EnergyShares, FOOD_KINDS, Food, KindCheck,
    Level, NutrientCheck, ScorePart, Sex, Verdict, WeightCheck, food_kind_group, food_kind_label,
    number,
};

/// Logged days (of the last 14) before the food is judged.
pub const NEEDED_DAYS: u32 = 4;

/// The days the food is judged over.
pub const WINDOW_DAYS: u32 = 14;

/// What the targets are worked out from.
#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    pub goal: BodyGoal,
    /// The latest weight and its day.
    pub weight: Option<(f64, String)>,
    /// Fat-free mass of the latest body scan, kilograms.
    pub fat_free_kg: Option<f64>,
    pub sex: Option<Sex>,
    pub age: Option<u32>,
    pub height_cm: Option<f64>,
    /// Gym sessions a week, and whether they are the logged ones (or only
    /// the planned).
    pub sessions: f64,
    pub sessions_logged: bool,
    /// The watch's active kilocalories a day, with the days averaged.
    pub active_kcal: Option<(f64, u32)>,
    /// The watch's steps a day.
    pub steps: Option<f64>,
}

/// `value` to the nearest `step` (0.1, 0.5, 5…), without the float dust a
/// multiplication by a fraction leaves.
pub(crate) fn round_to(value: f64, step: f64) -> f64 {
    if step >= 1.0 {
        (value / step).round() * step
    } else {
        let parts = (1.0 / step).round();
        (value * parts).round() / parts
    }
}

/// The energy spent and to eat, or what is missing to say ("your height").
pub fn energy(p: &Profile) -> Result<Energy, Vec<String>> {
    let mut missing = Vec::new();
    if p.weight.is_none() {
        missing.push("your weight (Body)".to_owned());
    }
    if p.fat_free_kg.is_none() {
        for (there, what) in [
            (p.sex.is_some(), "your sex (Plan)"),
            (p.age.is_some(), "your year of birth (Plan)"),
            (p.height_cm.is_some(), "your height (Plan)"),
        ] {
            if !there {
                missing.push(what.to_owned());
            }
        }
    }
    let Some((weight, weight_date)) = p.weight.clone().filter(|_| missing.is_empty()) else {
        return Err(missing);
    };
    let (resting, resting_from) = match (p.fat_free_kg, p.sex, p.age, p.height_cm) {
        (Some(fat_free), ..) => (
            370.0 + 21.6 * fat_free,
            format!(
                "Katch-McArdle, from the {} kg fat-free mass of your last scan",
                number(fat_free)
            ),
        ),
        (None, Some(sex), Some(age), Some(height)) => (
            10.0 * weight + 6.25 * height - 5.0 * f64::from(age)
                + match sex {
                    Sex::Male => 5.0,
                    Sex::Female => -161.0,
                },
            "Mifflin-St Jeor, from your weight, height, age and sex".to_owned(),
        ),
        _ => return Err(missing),
    };
    let (activity, activity_from) = match p.active_kcal {
        // A tenth of what is eaten goes to digesting it.
        Some((active, days)) => (
            ((resting + active) / 0.9 / resting).clamp(1.2, 2.4),
            format!(
                "your watch's active calories ({} a day over {days} days)",
                number(active.round())
            ),
        ),
        None => {
            let (base, steps) = match p.steps {
                None => (1.3, "no step count".to_owned()),
                Some(s) => (
                    match s {
                        s if s < 5000.0 => 1.2,
                        s if s < 7500.0 => 1.3,
                        s if s < 10_000.0 => 1.4,
                        _ => 1.5,
                    },
                    format!("{} steps a day", number(round_to(s, 100.0))),
                ),
            };
            (
                base + 0.075 * p.sessions.min(6.0),
                format!(
                    "{} and {} gym sessions a week ({})",
                    steps,
                    number(round_to(p.sessions, 0.5)),
                    if p.sessions_logged {
                        "as logged"
                    } else {
                        "as planned"
                    }
                ),
            )
        }
    };
    let spent = resting * activity;
    let target = match p.goal {
        // A fifth under what is spent, never under resting.
        BodyGoal::LoseFat => (spent * 0.8).max(resting),
        BodyGoal::Maintain => spent,
        BodyGoal::BuildMuscle => spent * 1.1,
    };
    Ok(Energy {
        weight_kg: weight,
        weight_date,
        resting: round_to(resting, 10.0),
        resting_from,
        activity: round_to(activity, 0.01),
        activity_from,
        spent: round_to(spent, 10.0),
        target: round_to(target, 10.0),
    })
}

/// Protein, carbohydrates, fat and fibre for `energy`, not yet compared
/// with any food.
pub fn nutrients(p: &Profile, energy: &Energy) -> Vec<NutrientCheck> {
    let weight = energy.weight_kg;
    // Protein needs follow the lean body, not the fat on it: over a BMI of
    // 30 they are counted for the weight at a BMI of 25.
    let reference = p
        .height_cm
        .map(|h| 25.0 * (h / 100.0).powi(2))
        .filter(|at_25| weight > at_25 * 1.2)
        .unwrap_or(weight);
    let trains = p.sessions >= 2.0;
    let (protein_per_kg, protein_why) = match (p.goal, trains) {
        (BodyGoal::LoseFat, _) => (
            2.0,
            "High, to keep your muscle while you eat less than you spend.",
        ),
        (BodyGoal::BuildMuscle, _) => (
            1.8,
            "High: muscle is built from it, and more than about 1.6 g per kg adds little.",
        ),
        (BodyGoal::Maintain, true) => (1.6, "High, because you lift: it repairs and keeps muscle."),
        (BodyGoal::Maintain, false) => (
            1.2,
            "A margin over the 0.8 g per kg everyone needs; more once you train twice a week.",
        ),
    };
    let protein = protein_per_kg * reference;
    let fat_share = match p.goal {
        BodyGoal::Maintain => 0.30,
        BodyGoal::LoseFat | BodyGoal::BuildMuscle => 0.25,
    };
    let fat = (energy.target * fat_share / 9.0).max(0.6 * weight);
    let carbs = ((energy.target - 4.0 * protein - 9.0 * fat) / 4.0).max(0.0);
    let fibre = (energy.target / 1000.0 * 14.0).clamp(25.0, 45.0);
    let share =
        |grams: f64, kcal_per_gram: f64| (grams * kcal_per_gram / energy.target * 100.0).round();
    let carbs_per_kg = carbs / weight;
    let check =
        |key: &str, label: &str, level, grams: f64, step: f64, aim: f64, why: &str| NutrientCheck {
            key: key.to_owned(),
            label: label.to_owned(),
            level,
            grams: round_to(grams, step),
            per_kg: round_to(grams / weight, 0.1),
            aim,
            eaten: None,
            verdict: None,
            why: why.to_owned(),
        };
    vec![
        check(
            "protein",
            "Protein",
            match protein_per_kg {
                g if g >= 1.6 => Level::High,
                g if g >= 1.0 => Level::Medium,
                _ => Level::Low,
            },
            protein,
            5.0,
            share(protein, 4.0),
            protein_why,
        ),
        check(
            "carbs",
            "Carbohydrates",
            match carbs_per_kg {
                g if g > 5.0 => Level::High,
                g if g >= 3.0 => Level::Medium,
                _ => Level::Low,
            },
            carbs,
            5.0,
            share(carbs, 4.0),
            match carbs_per_kg {
                g if g > 5.0 => "High: you move a lot, and this is what fuels it.",
                g if g >= 3.0 => {
                    "What is left of your energy after protein and fat; enough to fuel your training."
                }
                _ => {
                    "What is left of your energy after protein and fat. Keep them around your training."
                }
            },
        ),
        check(
            "fat",
            "Fat",
            match fat * 9.0 / energy.target {
                s if s > 0.32 => Level::High,
                s if s >= 0.22 => Level::Medium,
                _ => Level::Low,
            },
            fat,
            5.0,
            share(fat, 9.0),
            match p.goal {
                BodyGoal::Maintain => {
                    "A moderate share, mostly from fish, nuts and oils rather than fried food."
                }
                _ => {
                    "On the lower side of moderate, to leave room for protein and carbohydrates; not lower, your hormones need it."
                }
            },
        ),
        check(
            "fibre",
            "Fibre",
            if fibre >= 30.0 {
                Level::High
            } else {
                Level::Medium
            },
            fibre,
            1.0,
            14.0,
            "14 g for every 1000 kcal: it fills, feeds the gut and keeps blood sugar even.",
        ),
    ]
}

/// A standard portion of each kind: (kind, its weight in grams, protein,
/// carbohydrates, fat, fibre), the last four in grams. Typical values from
/// food composition tables (USDA FoodData Central, the Dutch NEVO),
/// rounded: 150 g of cooked vegetables, a piece of fruit, 150 g of cooked
/// beans, 25 g of nuts, 120 g of fish or meat, two eggs, 200 g of yoghurt,
/// 30 g of cheese, 100 g of tofu, a shake, two slices of wholemeal bread or
/// 60 g of oats, white bread, pasta or rice between dry and cooked, 200 g
/// of potatoes, a spoon of oil, two spoons of sauce, 50 g of sweets, a
/// portion of fries or a burger's worth of frying, 40 g of crisps, 50 g of
/// sausage or ham, a can of soft drink, a glass of water, coffee or juice.
/// A weight of 0 is a kind that is not counted by weight (a shake is a
/// shake, whatever the glass). Alcohol is counted by the drink
/// ([`ALCOHOL_GRAMS`]).
pub const PORTIONS: [(&str, f64, f64, f64, f64, f64); 26] = [
    ("vegetables", 150.0, 3.0, 8.0, 0.5, 4.0),
    ("fruit", 130.0, 1.0, 17.0, 0.3, 3.0),
    ("legumes", 150.0, 12.0, 27.0, 1.0, 10.0),
    ("nuts", 25.0, 5.0, 3.0, 14.0, 2.0),
    ("fish", 120.0, 25.0, 0.0, 8.0, 0.0),
    ("poultry", 120.0, 30.0, 0.0, 5.0, 0.0),
    ("red_meat", 120.0, 30.0, 0.0, 15.0, 0.0),
    ("eggs", 110.0, 13.0, 1.0, 11.0, 0.0),
    ("dairy", 200.0, 9.0, 9.0, 7.0, 0.0),
    ("cheese", 30.0, 7.0, 0.5, 9.0, 0.0),
    ("plant_protein", 100.0, 12.0, 2.0, 7.0, 1.0),
    ("protein_supplement", 0.0, 24.0, 4.0, 2.0, 0.0),
    ("whole_grains", 80.0, 8.0, 40.0, 3.0, 6.0),
    ("refined_grains", 120.0, 7.0, 55.0, 1.0, 2.0),
    ("potatoes", 200.0, 4.0, 34.0, 0.2, 4.0),
    ("oils", 10.0, 0.0, 0.0, 10.0, 0.0),
    ("sauces", 30.0, 0.5, 5.0, 4.0, 0.3),
    ("sweets", 50.0, 3.0, 30.0, 12.0, 1.0),
    ("fried", 150.0, 5.0, 35.0, 20.0, 3.0),
    ("snacks", 40.0, 2.5, 21.0, 13.0, 1.5),
    ("processed_meat", 50.0, 9.0, 1.0, 13.0, 0.0),
    ("sugary_drinks", 330.0, 0.0, 35.0, 0.0, 0.0),
    ("water", 250.0, 0.0, 0.0, 0.0, 0.0),
    ("coffee_tea", 250.0, 0.0, 0.0, 0.0, 0.0),
    ("juice", 200.0, 1.0, 20.0, 0.0, 0.5),
    ("diet_drinks", 330.0, 0.0, 0.0, 0.0, 0.0),
];

/// Grams of alcohol in a standard drink, and of carbohydrates with it.
pub const ALCOHOL_GRAMS: f64 = 10.0;
const DRINK_CARBS: f64 = 4.0;

/// The portions of a kind on a day from which the kind counts as eaten
/// that day: a square of chocolate is not a day of sweets, and a slice of
/// tomato not a day of vegetables.
pub const COUNTS: f64 = 0.25;

/// What a pile of entries gives: grams of each nutrient and the energy,
/// by the pack where a food has a product, by standard portions otherwise.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Eaten {
    pub protein: f64,
    pub carbs: f64,
    pub fat: f64,
    pub fibre: f64,
    pub alcohol: f64,
    /// Kilocalories: each pack's own where it states them, else those of
    /// the grams ([`Eaten::of_grams`]).
    pub energy: f64,
}

impl Eaten {
    pub fn kcal(&self) -> f64 {
        self.energy
    }

    /// The kilocalories in the grams themselves: 4 a gram of protein and
    /// of carbohydrates, 9 of fat, 7 of alcohol.
    fn of_grams(&self) -> f64 {
        4.0 * self.protein + 4.0 * self.carbs + 9.0 * self.fat + 7.0 * self.alcohol
    }

    fn add(&mut self, more: &Eaten) {
        self.protein += more.protein;
        self.carbs += more.carbs;
        self.fat += more.fat;
        self.fibre += more.fibre;
        self.alcohol += more.alcohol;
        self.energy += more.energy;
    }

    /// The same food, `times` as much of it.
    fn times(&self, times: f64) -> Eaten {
        Eaten {
            protein: self.protein * times,
            carbs: self.carbs * times,
            fat: self.fat * times,
            fibre: self.fibre * times,
            alcohol: self.alcohol * times,
            energy: self.energy * times,
        }
    }
}

/// The standard drinks in `entries`: an entry sorted as alcohol with no
/// count of its own is one drink.
pub fn drinks<'a>(entries: impl IntoIterator<Item = &'a Food>) -> f64 {
    entries
        .into_iter()
        .filter(|f| f.kinds.iter().flatten().any(|k| k == "alcohol"))
        .fold(0.0, |sum, f| sum + f.drinks.unwrap_or(1.0))
}

/// What a measure weighs when nothing else says: a Dutch slice, cup,
/// glass, tablespoon and teaspoon, in grams. A piece, a portion and a pack
/// are as heavy as the food they are of.
const UNIT_GRAMS: [(&str, f64); 5] = [
    ("slice", 30.0),
    ("cup", 150.0),
    ("glass", 200.0),
    ("spoon", 15.0),
    ("teaspoon", 5.0),
];

/// What `food` weighs: as it is kept, else by its measure.
fn weight_of(food: &Food) -> Option<f64> {
    food.grams.filter(|g| *g > 0.0).or_else(|| {
        let (_, each) = UNIT_GRAMS.iter().find(|(unit, _)| *unit == food.unit)?;
        Some(food.amount.filter(|a| *a > 0.0)? * each)
    })
}

/// What `food` is taken to weigh for its product's figures when nothing
/// says: its servings, else a standard portion of its kinds (together for
/// a dish; a drink is one glass, whatever is in it). `None` for what is
/// not counted by weight, such as a drink of alcohol.
fn usual_weight(food: &Food) -> Option<f64> {
    let kinds = food.kinds.as_deref().unwrap_or_default();
    if kinds.iter().any(|k| k == "alcohol") {
        return None;
    }
    let standard = kinds
        .iter()
        .filter_map(|k| PORTIONS.iter().find(|(key, ..)| key == k))
        .map(|p| (p.0, p.1));
    let drink = standard
        .clone()
        .any(|(k, _)| matches!(food_kind_group(k), "drinks") || k == "sugary_drinks");
    let standard = if drink {
        standard.map(|(_, g)| g).fold(0.0, f64::max)
    } else {
        standard.map(|(_, g)| g).sum()
    };
    let one = food
        .product
        .as_ref()
        .and_then(|p| p.serving_g)
        .or((standard > 0.0).then_some(standard))?;
    let times = match food.unit.as_str() {
        "portion" => food.amount.unwrap_or(1.0),
        _ => 1.0,
    };
    Some(one * times)
}

/// The standard portions `food` counts as, kind by kind. With a weight it
/// is the weight over the kind's portion (shared evenly between the kinds
/// that are counted by weight, so not with a shake or a drink of alcohol);
/// written in portions it is that many; with no amount it is one portion
/// of each kind. Alcohol is its drinks. Never less than a
/// twentieth or more than eight of anything in one entry.
pub fn portions(food: &Food) -> Vec<(&str, f64)> {
    let kinds = food.kinds.as_deref().unwrap_or_default();
    let standard_of = |kind: &str| {
        PORTIONS
            .iter()
            .find(|(key, ..)| *key == kind)
            .map_or(0.0, |p| p.1)
    };
    let weighed = kinds.iter().filter(|k| standard_of(k) > 0.0).count().max(1) as f64;
    let weight = weight_of(food);
    kinds
        .iter()
        .map(|kind| {
            let standard = standard_of(kind);
            let count = if kind == "alcohol" {
                food.drinks.unwrap_or(1.0)
            } else if let Some(grams) = weight.filter(|_| standard > 0.0) {
                grams / weighed / standard
            } else if food.unit == "portion" {
                food.amount.unwrap_or(1.0)
            } else {
                1.0
            };
            (kind.as_str(), count.clamp(0.05, 8.0))
        })
        .collect()
}

/// The portions of `kind` in `entries`.
pub fn portions_of<'a>(entries: impl IntoIterator<Item = &'a Food>, kind: &str) -> f64 {
    entries
        .into_iter()
        .flat_map(portions)
        .filter(|(k, _)| *k == kind)
        .fold(0.0, |sum, (_, n)| sum + n)
}

/// What `food` gives by its product's pack: the pack's figures for 100 g
/// times what the food weighs. `None` without a product, a weight, or the
/// pack's protein, carbohydrates and fat. Alcohol stays counted by the
/// drink. The energy is the pack's own where it states it.
pub fn by_pack(food: &Food) -> Option<Eaten> {
    pack_gives(food, weight_of(food)?)
}

/// [`by_pack`] for `grams` of the food.
fn pack_gives(food: &Food, grams: f64) -> Option<Eaten> {
    let product = food.product.as_ref()?;
    let times = grams / 100.0;
    let alcohol = food.kinds.iter().flatten().any(|k| k == "alcohol");
    let mut pack = Eaten {
        protein: product.protein? * times,
        carbs: product.carbs? * times,
        fat: product.fat? * times,
        fibre: product.fibre.unwrap_or(0.0) * times,
        alcohol: if alcohol {
            food.drinks.unwrap_or(1.0) * ALCOHOL_GRAMS
        } else {
            0.0
        },
        energy: 0.0,
    };
    pack.energy = product
        .kcal
        .map_or(pack.of_grams(), |kcal| kcal * times)
        .round();
    Some(pack)
}

/// The kilocalories in `food` by its product's pack and its weight: the
/// pack's own energy, or the energy of its protein, carbohydrates and fat.
pub fn kcal_by_pack(food: &Food) -> Option<f64> {
    pack_kcal(food, weight_of(food)?)
}

/// [`kcal_by_pack`] for `grams` of the food.
fn pack_kcal(food: &Food, grams: f64) -> Option<f64> {
    match food.product.as_ref()?.kcal {
        Some(kcal) => Some((kcal * grams / 100.0).round()),
        None => pack_gives(food, grams).map(|e| e.kcal()),
    }
}

/// What `food` gives by the standard portion of each of its kinds, as
/// many times as it counts ([`portions`]).
fn by_portions(food: &Food) -> Eaten {
    let mut sum = Eaten::default();
    for (kind, count) in portions(food) {
        if kind == "alcohol" {
            sum.alcohol += count * ALCOHOL_GRAMS;
            sum.carbs += count * DRINK_CARBS;
        } else if let Some((_, _, protein, carbs, fat, fibre)) =
            PORTIONS.iter().find(|(key, ..)| *key == kind)
        {
            sum.protein += count * protein;
            sum.carbs += count * carbs;
            sum.fat += count * fat;
            sum.fibre += count * fibre;
        }
    }
    sum.energy = sum.of_grams();
    sum
}

/// What one food gives. With a product and a weight it is what the pack
/// says ([`by_pack`]). A pack that states its energy but not its protein,
/// carbohydrates and fat gives that energy, shared out as the standard
/// portions of the food's kinds would share it. A product without a
/// weight is taken for a usual portion of it: what the food is says more
/// than its kinds do. Any other sorted entry gives its standard portions.
pub fn of(food: &Food) -> Eaten {
    let grams = weight_of(food).or_else(|| usual_weight(food));
    if let Some(pack) = grams.and_then(|g| pack_gives(food, g)) {
        return pack;
    }
    let standard = by_portions(food);
    match grams.and_then(|g| pack_kcal(food, g)) {
        Some(kcal) if standard.energy > 0.0 => standard.times(kcal / standard.energy),
        Some(kcal) => Eaten {
            energy: kcal,
            ..Eaten::default()
        },
        None => standard,
    }
}

/// What the entries give, each as [`of`] counts it: so the day's energy
/// is the sum of the kilocalories shown food by food.
pub fn eaten<'a>(entries: impl IntoIterator<Item = &'a Food>) -> Eaten {
    let mut sum = Eaten::default();
    for food in entries {
        sum.add(&of(food));
    }
    sum
}

/// How much of a day's targets `eaten` meets: the energy against
/// `energy`'s target, then each nutrient in grams against its aim.
pub fn met(eaten: &Eaten, energy: &Energy, nutrients: &[NutrientCheck]) -> Vec<DayMet> {
    let one = |key: &str, label: &str, eaten: f64, aim: f64, unit: &str| DayMet {
        key: key.to_owned(),
        label: label.to_owned(),
        eaten,
        aim,
        unit: unit.to_owned(),
    };
    let mut met = vec![one(
        "energy",
        "Energy",
        round_to(eaten.kcal(), 10.0),
        energy.target,
        "kcal",
    )];
    for n in nutrients {
        let grams = match n.key.as_str() {
            "protein" => eaten.protein,
            "carbs" => eaten.carbs,
            "fat" => eaten.fat,
            "fibre" => eaten.fibre,
            _ => continue,
        };
        met.push(one(&n.key, &n.label, grams.round(), n.grams, "g"));
    }
    met
}

/// Where the energy of what was eaten comes from, in whole percents;
/// `None` when it gives no energy (water, black coffee).
pub fn shares(eaten: &Eaten) -> Option<EnergyShares> {
    let kcal = eaten.kcal();
    (kcal > 0.0).then(|| {
        let of = |grams: f64, each: f64| (grams * each / kcal * 100.0).round();
        EnergyShares {
            protein: of(eaten.protein, 4.0),
            carbs: of(eaten.carbs, 4.0),
            fat: of(eaten.fat, 9.0),
            alcohol: of(eaten.alcohol, 7.0),
        }
    })
}

/// The parts of a day's score: (key, label, points, the kinds counted, the
/// portions that earn all the points; for a part to keep down, the
/// portions at which nothing is left). The good parts follow what the
/// week's aims ask of a single day; the two to keep down start full.
const DAY_PARTS: [(&str, &str, f64, &[&str], f64); 7] = [
    ("vegetables", "Vegetables", 15.0, &["vegetables"], 2.0),
    ("fruit", "Fruit", 10.0, &["fruit"], 2.0),
    ("whole_grains", "Whole grains", 10.0, &["whole_grains"], 1.0),
    (
        "protein",
        "Protein foods",
        20.0,
        &[
            "fish",
            "poultry",
            "red_meat",
            "eggs",
            "dairy",
            "cheese",
            "plant_protein",
            "protein_supplement",
            "legumes",
        ],
        3.0,
    ),
    (
        "extras",
        "Beans, nuts or fish",
        10.0,
        &["legumes", "nuts", "fish"],
        1.0,
    ),
    (
        "treats",
        "Treats kept down",
        10.0,
        &[
            "sweets",
            "fried",
            "snacks",
            "processed_meat",
            "sugary_drinks",
        ],
        2.0,
    ),
    ("alcohol", "Alcohol kept down", 5.0, &["alcohol"], 3.0),
];

/// The points of a day's energy against its target.
const ENERGY_POINTS: f64 = 20.0;

/// How far from the energy target still earns all its points, and how far
/// earns none, as shares of the target.
const ENERGY_NEAR: f64 = 0.1;
const ENERGY_FAR: f64 = 0.5;

/// What a day is held against for the owner's goal: the kilocalories to
/// eat and the grams of protein.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DayAims {
    pub kcal: f64,
    pub protein: f64,
}

impl DayAims {
    /// From the targets worked out for the goal; `None` without a protein
    /// target or an energy target to hold a day against.
    pub fn of(energy: &Energy, nutrients: &[NutrientCheck]) -> Option<Self> {
        let protein = nutrients.iter().find(|n| n.key == "protein")?.grams;
        (energy.target > 0.0 && protein > 0.0).then_some(Self {
            kcal: energy.target,
            protein,
        })
    }
}

/// A day's food as a score of 0 to 100: this app's own sum, so that a
/// single day can be read against the goal. With `aims`, the energy earns
/// its points within a tenth of the target and none from half off it,
/// under or over, and the protein earns its points by the gram. Then the
/// things the week's aims look at: two portions of vegetables and of
/// fruit, one of whole grains and one of beans, nuts or fish earn their
/// points in full, less in proportion; treats lose theirs by two portions,
/// and alcohol from the second drink to the third. Without `aims` (the
/// body's figures are missing) the energy is left out, three portions of
/// protein foods stand in for the grams, and the rest is brought to 100.
/// `None` with nothing sorted.
pub fn day_score<'a>(
    entries: impl IntoIterator<Item = &'a Food> + Clone,
    aims: Option<DayAims>,
) -> Option<DayScore> {
    if !entries.clone().into_iter().any(|f| f.kinds.is_some()) {
        return None;
    }
    let given = eaten(entries.clone());
    let part = |key: &str, label: &str, max: f64, share: f64, detail: String| ScorePart {
        key: key.to_owned(),
        label: label.to_owned(),
        points: round_to(max * share.clamp(0.0, 1.0), 0.1),
        max,
        detail,
    };
    let mut parts: Vec<ScorePart> = Vec::new();
    if let Some(aims) = aims {
        let off = ((given.kcal() - aims.kcal) / aims.kcal).abs();
        parts.push(part(
            "energy",
            "Energy",
            ENERGY_POINTS,
            1.0 - (off - ENERGY_NEAR) / (ENERGY_FAR - ENERGY_NEAR),
            format!(
                "{} of {} kcal",
                number(round_to(given.kcal(), 10.0)),
                number(aims.kcal)
            ),
        ));
    }
    parts.extend(DAY_PARTS.iter().map(|&(key, label, max, kinds, full)| {
        let had = kinds
            .iter()
            .fold(0.0, |sum, kind| sum + portions_of(entries.clone(), kind));
        let (label, share, detail) = match (key, aims) {
            ("protein", Some(aims)) => (
                "Protein",
                given.protein / aims.protein,
                format!(
                    "{} of {} g",
                    number(given.protein.round()),
                    number(aims.protein)
                ),
            ),
            ("alcohol", _) => (
                label,
                1.0 - (had - 1.0) / (full - 1.0),
                format!("{} drinks, 1 at most", number(round_to(had, 0.1))),
            ),
            ("treats", _) => (
                label,
                1.0 - had / full,
                format!("{} portions", number(round_to(had, 0.1))),
            ),
            _ => (
                label,
                had / full,
                format!(
                    "{} of {} portions",
                    number(round_to(had, 0.1)),
                    number(full)
                ),
            ),
        };
        part(key, label, max, share, detail)
    }));
    Some(DayScore {
        score: out_of_100(&parts),
        parts,
    })
}

/// The parts' points over what they could give, as 0 to 100.
fn out_of_100(parts: &[ScorePart]) -> u32 {
    let max: f64 = parts.iter().map(|p| p.max).sum();
    let points: f64 = parts.iter().map(|p| p.points).sum();
    if max > 0.0 {
        (points / max * 100.0).round() as u32
    } else {
        0
    }
}

/// The good parts of a day's score that `entries` have not filled: (key,
/// label, the portions had, the portions that earn all its points, the
/// kinds that count for it). Not the two parts to keep down.
pub fn day_short(
    entries: &[Food],
) -> Vec<(
    &'static str,
    &'static str,
    f64,
    f64,
    &'static [&'static str],
)> {
    DAY_PARTS
        .iter()
        .filter(|(key, ..)| !matches!(*key, "treats" | "alcohol"))
        .map(|&(key, label, _, kinds, full)| {
            let had = kinds
                .iter()
                .fold(0.0, |sum, kind| sum + portions_of(entries, kind));
            (key, label, round_to(had, 0.1), full, kinds)
        })
        .filter(|(_, _, had, full, _)| had < full)
        .collect()
}

/// Fill what the food gives into `nutrients`, with the verdicts.
pub fn compare(nutrients: &mut [NutrientCheck], eaten: &Eaten) {
    let kcal = eaten.kcal();
    if kcal <= 0.0 {
        return;
    }
    for n in nutrients {
        let share = |grams: f64, kcal_per_gram: f64| grams * kcal_per_gram / kcal * 100.0;
        // (what the food gives, how far under the aim is fine / close, and
        // the same for over).
        let (value, under, over) = match n.key.as_str() {
            // More protein than aimed for is no trouble.
            "protein" => (share(eaten.protein, 4.0), (2.0, 6.0), (f64::MAX, f64::MAX)),
            "carbs" => (share(eaten.carbs, 4.0), (7.0, 14.0), (7.0, 14.0)),
            "fat" => (share(eaten.fat, 9.0), (8.0, 14.0), (5.0, 10.0)),
            "fibre" => (
                eaten.fibre / kcal * 1000.0,
                (1.0, 4.0),
                (f64::MAX, f64::MAX),
            ),
            _ => continue,
        };
        let value = value.round();
        let (fine, close) = if value < n.aim { under } else { over };
        let gap = (value - n.aim).abs();
        n.eaten = Some(value);
        n.verdict = Some(if gap <= fine {
            Verdict::OnTrack
        } else if gap <= close {
            Verdict::Close
        } else {
            Verdict::Off
        });
    }
}

/// How often each kind should be eaten: (kind, more is better, the days a
/// week to reach or stay under, the days a week that score nothing when it
/// is one to keep down). After the Mediterranean diet screener, DASH and
/// the Dutch dietary guidelines: vegetables and fruit daily, whole grains
/// most days, beans, nuts and fish weekly; red meat on few days, processed
/// meat, sweets, fried food, snacks and sugary drinks seldom.
const AIMS: [(&str, bool, f64, f64); 12] = [
    ("vegetables", true, 7.0, 0.0),
    ("fruit", true, 7.0, 0.0),
    ("whole_grains", true, 5.0, 0.0),
    ("legumes", true, 2.0, 0.0),
    ("nuts", true, 3.0, 0.0),
    ("fish", true, 2.0, 0.0),
    ("red_meat", false, 3.0, 7.0),
    ("processed_meat", false, 1.0, 4.0),
    ("sweets", false, 2.0, 6.0),
    ("fried", false, 1.0, 4.0),
    ("snacks", false, 2.0, 5.0),
    ("sugary_drinks", false, 1.0, 5.0),
];

/// The treats that count double against losing fat: their aim is halved.
const ENERGY_DENSE: [&str; 4] = ["sweets", "fried", "snacks", "sugary_drinks"];

/// Standard drinks a week without a limit of the owner's own: one a day at
/// most (the Dutch Health Council's guideline).
const DRINKS_A_WEEK: f64 = 7.0;

fn verdict_of(score: f64) -> Verdict {
    match score {
        s if s >= 8.0 => Verdict::OnTrack,
        s if s >= 5.0 => Verdict::Close,
        _ => Verdict::Off,
    }
}

/// Every kind with an aim, scored. `days_with(kind)` is the number of
/// logged days the kind was eaten on, of `logged` days; `drinks` the
/// standard drinks over those days.
pub fn kinds(
    goal: BodyGoal,
    logged: u32,
    days_with: impl Fn(&str) -> u32,
    drinks: f64,
    drinks_limit: Option<f64>,
) -> Vec<KindCheck> {
    if logged == 0 {
        return Vec::new();
    }
    let a_week = 7.0 / f64::from(logged);
    let keep_down = |per_week: f64, aim: f64, nothing: f64| {
        (10.0 * (nothing - per_week) / (nothing - aim)).clamp(0.0, 10.0)
    };
    let mut checks: Vec<KindCheck> = AIMS
        .iter()
        .map(|&(kind, more, aim, nothing)| {
            let per_week = f64::from(days_with(kind)) * a_week;
            let aim = if goal == BodyGoal::LoseFat && ENERGY_DENSE.contains(&kind) {
                aim / 2.0
            } else {
                aim
            };
            let score = if more {
                (10.0 * per_week / aim).min(10.0)
            } else {
                keep_down(per_week, aim, nothing)
            };
            KindCheck {
                kind: kind.to_owned(),
                more,
                per_week: round_to(per_week, 0.5),
                aim,
                score: round_to(score, 0.1),
                verdict: verdict_of(score),
            }
        })
        .collect();
    let per_week = drinks * a_week;
    let aim = drinks_limit.unwrap_or(DRINKS_A_WEEK);
    let score = keep_down(per_week, aim, aim + 7.0);
    checks.push(KindCheck {
        kind: "alcohol".to_owned(),
        more: false,
        per_week: round_to(per_week, 0.5),
        aim,
        score: round_to(score, 0.1),
        verdict: verdict_of(score),
    });
    checks
}

/// The two weeks as a score of 0 to 100, with its parts: half of it the
/// kinds of food (their scores together), a quarter the protein against
/// its share of the energy, a quarter the weight's course against the
/// goal's band, which is how the energy is read. A part that cannot be
/// judged yet (no targets, too few weighings) is left out and the rest
/// brought to 100. `None` without kinds.
pub fn score(
    kinds: &[KindCheck],
    nutrients: &[NutrientCheck],
    weight: Option<&WeightCheck>,
) -> Option<(u32, Vec<ScorePart>)> {
    if kinds.is_empty() {
        return None;
    }
    let part = |key: &str, label: &str, max: f64, share: f64, detail: String| ScorePart {
        key: key.to_owned(),
        label: label.to_owned(),
        points: round_to(max * share.clamp(0.0, 1.0), 0.1),
        max,
        detail,
    };
    let on_track = kinds
        .iter()
        .filter(|k| k.verdict == Verdict::OnTrack)
        .count();
    let mut parts = vec![part(
        "kinds",
        "Kinds of food",
        50.0,
        kinds.iter().map(|k| k.score).sum::<f64>() / kinds.len() as f64 / 10.0,
        format!("{on_track} of {} on track", kinds.len()),
    )];
    let protein = nutrients
        .iter()
        .find(|n| n.key == "protein" && n.aim > 0.0)
        .and_then(|n| Some((n.eaten?, n.aim)));
    if let Some((eaten, aim)) = protein {
        parts.push(part(
            "protein",
            "Protein",
            25.0,
            eaten / aim,
            format!("{}% of your energy, aim {}%", number(eaten), number(aim)),
        ));
    }
    if let Some(w) = weight {
        parts.push(part(
            "weight",
            "Weight's course",
            25.0,
            match w.verdict {
                Verdict::OnTrack => 1.0,
                Verdict::Close => 0.5,
                Verdict::Off => 0.0,
            },
            format!(
                "{} kg a week, aim {} to {}",
                number(w.per_week),
                number(w.aim_low),
                number(w.aim_high)
            )
            .replace('-', "−"),
        ));
    }
    Some((out_of_100(&parts), parts))
}

/// The middle value (the mean of the two middle ones); 0 for none.
pub fn median(values: &mut [f64]) -> f64 {
    values.sort_by(f64::total_cmp);
    let n = values.len();
    match n {
        0 => 0.0,
        _ if n % 2 == 1 => values[n / 2],
        _ => (values[n / 2 - 1] + values[n / 2]) / 2.0,
    }
}

/// The weight's course: a line fitted to `weighings` (day number,
/// kilograms) of the last four weeks, against the band for the goal. Needs
/// three weighings at least ten days apart.
pub fn weight(goal: BodyGoal, weighings: &[(f64, f64)]) -> Option<WeightCheck> {
    let n = weighings.len() as f64;
    let first = weighings
        .iter()
        .map(|(d, _)| *d)
        .fold(f64::INFINITY, f64::min);
    let last = weighings
        .iter()
        .map(|(d, _)| *d)
        .fold(f64::NEG_INFINITY, f64::max);
    if weighings.len() < 3 || last - first < 10.0 {
        return None;
    }
    let mean_kg = weighings.iter().map(|(_, kg)| kg).sum::<f64>() / n;
    // Theil-Sen: the middle of the slopes between every two weighings on
    // different days. One odd morning (a salty dinner, a missed week)
    // moves a least-squares line; it does not move the middle.
    let mut slopes: Vec<f64> = weighings
        .iter()
        .enumerate()
        .flat_map(|(i, a)| weighings[i + 1..].iter().map(move |b| (a, b)))
        .filter(|(a, b)| a.0 != b.0)
        .map(|(a, b)| (b.1 - a.1) / (b.0 - a.0))
        .collect();
    let per_day = median(&mut slopes);
    let per_week = per_day * 7.0;
    // Percent of body weight a week: losing a quarter to one percent keeps
    // muscle; gaining slowly keeps the gain lean.
    let (low, high) = match goal {
        BodyGoal::LoseFat => (-1.0, -0.25),
        BodyGoal::Maintain => (-0.25, 0.25),
        BodyGoal::BuildMuscle => (0.1, 0.5),
    };
    let percent = mean_kg / 100.0;
    let (aim_low, aim_high) = (low * percent, high * percent);
    let outside = (aim_low - per_week).max(per_week - aim_high);
    Some(WeightCheck {
        per_week: round_to(per_week, 0.05),
        aim_low: round_to(aim_low, 0.05),
        aim_high: round_to(aim_high, 0.05),
        weighings: weighings.len() as u32,
        verdict: if outside <= 0.0 {
            Verdict::OnTrack
        } else if outside <= 0.2 * percent {
            Verdict::Close
        } else {
            Verdict::Off
        },
    })
}

/// The energy in a kilogram of body weight gained or lost, in
/// kilocalories: the 3500 kcal a pound of Wishnofsky (1958). Over weeks,
/// with fat and lean tissue changing together, it holds well enough (Hall
/// 2008 puts mixed loss near it); over days water drowns it, which is why
/// only a fitted four-week course is turned into energy.
pub const KCAL_PER_KG: f64 = 7700.0;

/// Whether the owner eats over or under the target, from the weight's
/// course: what was eaten is what was spent plus what the body stored (or
/// less what it gave up). The verdict is the weight's own, so the two
/// never disagree; inside the goal's band the food is on target whatever
/// the small difference in kilocalories.
pub fn balance(energy: &Energy, weight: &WeightCheck) -> EnergyBalance {
    let eaten = energy.spent + weight.per_week * KCAL_PER_KG / 7.0;
    // A weighing is good to about half a kilogram of water and gut, so
    // the course of three of them over four weeks to an eighth of a
    // kilogram a week; more weighings narrow it.
    let margin = 0.125 * KCAL_PER_KG / 7.0 / (f64::from(weight.weighings.max(3)) / 3.0).sqrt();
    EnergyBalance {
        eaten: round_to(eaten, 10.0),
        target: energy.target,
        over: round_to(eaten - energy.target, 10.0),
        margin: round_to(margin, 10.0),
        verdict: weight.verdict,
    }
}

/// What to do instead of a kind to keep down, and how to get one that is
/// short: (kind, the sentence).
const CHANGES: [(&str, &str); 14] = [
    (
        "sugary_drinks",
        "Swap the sugary drink for water or a sugar-free one",
    ),
    (
        "fried",
        "Swap the fried food for something baked or grilled",
    ),
    ("sweets", "Swap the sweets for fruit or yoghurt"),
    ("snacks", "Swap the salty snack for a handful of nuts"),
    (
        "processed_meat",
        "Swap the processed meat for poultry, fish or eggs",
    ),
    (
        "red_meat",
        "Swap some of the red meat for fish, poultry or beans",
    ),
    (
        "refined_grains",
        "Swap white bread, pasta or rice for wholemeal",
    ),
    ("alcohol", "Leave out a drink"),
    ("vegetables", "Add vegetables to a meal"),
    ("fruit", "Add a piece of fruit"),
    ("whole_grains", "Add oats or wholemeal bread"),
    ("legumes", "Add beans or lentils"),
    ("nuts", "Add a handful of nuts"),
    ("fish", "Add fish to a meal"),
];

fn change_for(kind: &str) -> Option<&'static str> {
    CHANGES.iter().find(|(k, _)| *k == kind).map(|(_, s)| *s)
}

/// What to skip, add or swap in one day's entries, four at most. The
/// swaps name the entry they are about. `over`: the day is heading over
/// the target (swaps first), under it (additions first), or not known.
pub fn day_changes(entries: &[Food], over: Option<bool>) -> Vec<String> {
    let has = |kind: &str| {
        entries
            .iter()
            .any(|f| f.kinds.iter().flatten().any(|k| k == kind))
    };
    if !entries.iter().any(|f| f.kinds.is_some()) {
        return Vec::new();
    }
    let mut swaps = Vec::new();
    for kind in [
        "sugary_drinks",
        "fried",
        "sweets",
        "snacks",
        "processed_meat",
        "alcohol",
        "refined_grains",
    ] {
        let skip = match kind {
            // One drink is a drink; white bread beside wholemeal is fine.
            "alcohol" => drinks(entries) < 2.0,
            "refined_grains" => has("whole_grains"),
            _ => false,
        };
        let named = entries
            .iter()
            .find(|f| f.kinds.iter().flatten().any(|k| k == kind));
        if let (false, Some(entry), Some(how)) = (skip, named, change_for(kind)) {
            swaps.push(format!("{how} ({}).", entry.name));
        }
    }
    let mut adds = Vec::new();
    if !has("vegetables") {
        adds.push("Add vegetables to a meal.".to_owned());
    }
    let protein = FOOD_KINDS
        .iter()
        .filter(|(_, _, group)| *group == "protein")
        .any(|(key, _, _)| has(key))
        || has("legumes");
    if !protein {
        adds.push("Add a protein: fish, poultry, eggs, dairy or beans.".to_owned());
    }
    if !has("fruit") {
        adds.push("Add a piece of fruit.".to_owned());
    }
    let mut out = if over == Some(false) {
        [adds, swaps].concat()
    } else {
        [swaps, adds].concat()
    };
    out.truncate(4);
    out
}

/// The same for a week, from the kinds that are off their aim, the
/// furthest first: three at most.
pub fn week_changes(kinds: &[KindCheck]) -> Vec<String> {
    let mut off: Vec<&KindCheck> = kinds
        .iter()
        .filter(|k| k.verdict != Verdict::OnTrack)
        .collect();
    off.sort_by(|a, b| a.score.total_cmp(&b.score));
    off.iter()
        .filter_map(|k| {
            let how = change_for(&k.kind)?;
            let label = food_kind_label(&k.kind).to_lowercase();
            Some(if k.kind == "alcohol" {
                format!(
                    "{how}: {} drinks a week, {} at most.",
                    number(k.per_week),
                    number(k.aim)
                )
            } else if k.more {
                format!(
                    "{how}: {label} on {}, aim for {}.",
                    days_a_week(k.per_week),
                    days_a_week(k.aim)
                )
            } else {
                format!(
                    "{how}: {label} on {}, {} at most.",
                    days_a_week(k.per_week),
                    days_a_week(k.aim)
                )
            })
        })
        .take(3)
        .collect()
}

/// Where a day ends against a usual one: `so_far` and `usual_rest` (what
/// is usually still logged after this hour) over `usual_day`, all in the
/// same portion energy, as percents; then kilocalories and a verdict
/// through `balance`, which says what a usual day really is. Within a
/// tenth of the target is on track, within a fifth close.
pub fn pace(
    so_far: f64,
    usual_rest: Option<f64>,
    usual_day: Option<f64>,
    balance: Option<&EnergyBalance>,
) -> (Option<f64>, Option<f64>, Option<f64>, Option<Verdict>) {
    let Some(usual) = usual_day.filter(|u| *u > 0.0) else {
        return (None, None, None, None);
    };
    let share = |kcal: f64| (kcal / usual * 100.0).round();
    let ends = usual_rest.map(|rest| share(so_far + rest));
    let kcal = ends
        .zip(balance)
        .map(|(e, b)| round_to(e / 100.0 * b.eaten, 50.0));
    let verdict = kcal
        .zip(balance)
        .map(|(kcal, b)| match ((kcal - b.target) / b.target).abs() {
            off if off <= 0.1 => Verdict::OnTrack,
            off if off <= 0.2 => Verdict::Close,
            _ => Verdict::Off,
        });
    (Some(share(so_far)), ends, kcal, verdict)
}

fn days_a_week(days: f64) -> String {
    if days >= 7.0 {
        "every day".to_owned()
    } else if days == 1.0 {
        "1 day a week".to_owned()
    } else {
        format!("{} days a week", number(days))
    }
}

/// What to change first: the weight's course, then the nutrients, then the
/// kinds furthest from their aim. Five at most.
pub fn advice(
    goal: BodyGoal,
    weight: Option<&WeightCheck>,
    balance: Option<&EnergyBalance>,
    nutrients: &[NutrientCheck],
    kinds: &[KindCheck],
) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(w) = weight.filter(|w| w.verdict != Verdict::OnTrack) {
        let course = match w.per_week {
            k if k > 0.0 => format!("going up {} kg a week", number(k)),
            k if k < 0.0 => format!("going down {} kg a week", number(-k)),
            _ => "standing still".to_owned(),
        };
        let aim = match goal {
            BodyGoal::LoseFat => format!(
                "to lose fat and keep muscle it should go down {} to {} kg a week",
                number(-w.aim_high),
                number(-w.aim_low)
            ),
            BodyGoal::Maintain => format!(
                "to stay as you are it should move less than {} kg a week",
                number(w.aim_high)
            ),
            BodyGoal::BuildMuscle => format!(
                "to build muscle without much fat it should go up {} to {} kg a week",
                number(w.aim_low),
                number(w.aim_high)
            ),
        };
        // How much less or more, when the energy is known: the distance
        // to the target, in steps of 50 and never more than 500 at once.
        let by = balance
            .map(|b| round_to(b.over.abs().clamp(50.0, 500.0), 50.0))
            .map(|kcal| format!("about {} kcal a day ", number(kcal)))
            .unwrap_or_else(|| "a little ".to_owned());
        let change = if w.per_week > w.aim_high {
            format!("Eat {by}less: smaller portions of starches and fewer treats.")
        } else {
            format!("Eat {by}more: a larger portion of starches and protein with your meals.")
        };
        out.push(format!("Your weight is {course}; {aim}. {change}"));
    }
    for n in nutrients {
        let (Some(eaten), Some(verdict)) = (n.eaten, n.verdict) else {
            continue;
        };
        if verdict == Verdict::OnTrack {
            continue;
        }
        let under = eaten < n.aim;
        let how = match (n.key.as_str(), under) {
            ("protein", true) => {
                "Have fish, poultry, eggs, dairy, beans or a shake with more of your meals."
            }
            ("fibre", true) => "Eat more vegetables, fruit, beans and whole grains.",
            ("fat", false) => "Less fried food, snacks, processed meat and sweets.",
            ("fat", true) => "Add nuts, oily fish or olive oil.",
            ("carbs", false) => {
                "Swap some bread, pasta, sweets or sugary drinks for protein and vegetables."
            }
            ("carbs", true) => "Add whole grains, potatoes or fruit, most of all around training.",
            _ => continue,
        };
        out.push(if n.key == "fibre" {
            format!(
                "Your food gives about {} g of fibre for every 1000 kcal; aim for {}. {how}",
                number(eaten),
                number(n.aim)
            )
        } else {
            format!(
                "{} gives about {}% of your energy; aim for about {}%. {how}",
                n.label,
                number(eaten),
                number(n.aim)
            )
        });
    }
    let mut off: Vec<&KindCheck> = kinds
        .iter()
        .filter(|k| k.verdict != Verdict::OnTrack)
        .collect();
    off.sort_by(|a, b| a.score.total_cmp(&b.score));
    for k in off {
        let label = food_kind_label(&k.kind);
        out.push(if k.kind == "alcohol" {
            format!(
                "Alcohol: about {} drinks a week; keep it to {}.",
                number(k.per_week),
                number(k.aim)
            )
        } else if k.more {
            format!(
                "{label}: on {} now; aim for {}.",
                days_a_week(k.per_week),
                days_a_week(k.aim)
            )
        } else {
            format!(
                "{label}: on {} now; keep it to {}.",
                days_a_week(k.per_week),
                days_a_week(k.aim)
            )
        });
    }
    out.truncate(5);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile() -> Profile {
        Profile {
            goal: BodyGoal::Maintain,
            weight: Some((80.0, "2026-12-01".into())),
            fat_free_kg: None,
            sex: Some(Sex::Male),
            age: Some(30),
            height_cm: Some(180.0),
            sessions: 3.0,
            sessions_logged: true,
            active_kcal: None,
            steps: None,
        }
    }

    fn food(kinds: &[&str], drinks: Option<f64>) -> Food {
        Food {
            kinds: Some(kinds.iter().map(|k| (*k).to_owned()).collect()),
            drinks,
            ..Food::default()
        }
    }

    #[test]
    fn resting_energy_follows_the_equations() {
        // Mifflin-St Jeor: 10 × 80 + 6.25 × 180 − 5 × 30 + 5 = 1780.
        let e = energy(&profile()).unwrap();
        assert_eq!(e.resting, 1780.0);
        // No steps: 1.3, and 0.075 for each of three sessions.
        assert_eq!(e.activity, 1.53);
        assert_eq!(e.spent, 2710.0);
        assert_eq!(e.target, e.spent);
        let woman = Profile {
            sex: Some(Sex::Female),
            ..profile()
        };
        assert_eq!(energy(&woman).unwrap().resting, 1610.0);
        // Katch-McArdle with a scan: 370 + 21.6 × 65 = 1774, and nothing
        // else about the body is needed.
        let scanned = Profile {
            fat_free_kg: Some(65.0),
            sex: None,
            age: None,
            height_cm: None,
            ..profile()
        };
        assert_eq!(energy(&scanned).unwrap().resting, 1770.0);
    }

    #[test]
    fn the_watch_and_the_goal_move_the_energy() {
        let watched = Profile {
            active_kcal: Some((500.0, 10)),
            ..profile()
        };
        let e = energy(&watched).unwrap();
        // (1780 + 500) / 0.9 = 2533.
        assert_eq!(e.spent, 2530.0);
        let lose = energy(&Profile {
            goal: BodyGoal::LoseFat,
            ..profile()
        })
        .unwrap();
        assert_eq!(lose.target, 2170.0);
        let build = energy(&Profile {
            goal: BodyGoal::BuildMuscle,
            ..profile()
        })
        .unwrap();
        assert_eq!(build.target, 2990.0);
        // Never under resting, however little is spent.
        let still = energy(&Profile {
            goal: BodyGoal::LoseFat,
            sessions: 0.0,
            steps: Some(2000.0),
            ..profile()
        })
        .unwrap();
        assert_eq!(still.target, still.resting);
    }

    #[test]
    fn what_is_missing_is_named() {
        let bare = Profile {
            weight: None,
            sex: None,
            age: None,
            height_cm: None,
            ..profile()
        };
        assert_eq!(
            energy(&bare).unwrap_err(),
            [
                "your weight (Body)",
                "your sex (Plan)",
                "your year of birth (Plan)",
                "your height (Plan)"
            ]
        );
    }

    #[test]
    fn nutrients_follow_the_goal_and_add_up_to_the_energy() {
        for goal in BodyGoal::ALL {
            let p = Profile { goal, ..profile() };
            let e = energy(&p).unwrap();
            let n = nutrients(&p, &e);
            let grams = |key: &str| n.iter().find(|n| n.key == key).unwrap().grams;
            let kcal = 4.0 * grams("protein") + 4.0 * grams("carbs") + 9.0 * grams("fat");
            assert!(
                (kcal - e.target).abs() < 60.0,
                "{goal:?}: {kcal} of {}",
                e.target
            );
        }
        let p = Profile {
            goal: BodyGoal::LoseFat,
            ..profile()
        };
        let n = nutrients(&p, &energy(&p).unwrap());
        assert_eq!(
            (n[0].grams, n[0].per_kg, n[0].level),
            (160.0, 2.0, Level::High)
        );
        assert_eq!(n[3].aim, 14.0);
        // Someone who does not train needs a medium amount.
        let idle = Profile {
            sessions: 0.0,
            ..profile()
        };
        let n = nutrients(&idle, &energy(&idle).unwrap());
        assert_eq!((n[0].grams, n[0].level), (95.0, Level::Medium));
        // Over a BMI of 30, protein is counted for the weight at 25.
        let heavy = Profile {
            weight: Some((120.0, "2026-12-01".into())),
            ..profile()
        };
        let n = nutrients(&heavy, &energy(&heavy).unwrap());
        assert_eq!(n[0].grams, 130.0);
    }

    #[test]
    fn the_energy_of_a_day_is_the_sum_of_what_each_pack_says() {
        use move_types::Product;
        let packed = |kinds: &[&str], grams: f64, product: Product| Food {
            grams: Some(grams),
            product: Some(product),
            ..food(kinds, None)
        };
        let entries = [
            // The pack's own energy, not that of its grams (4 × 3 + 4 × 60
            // + 9 × 20 would be 432 in 100 g).
            packed(
                &["sweets"],
                30.0,
                Product {
                    kcal: Some(456.0),
                    protein: Some(3.0),
                    carbs: Some(60.0),
                    fat: Some(20.0),
                    ..Product::default()
                },
            ),
            // A pack with its energy alone: 450 g of a bowl is not four
            // standard portions of sauce, it is the 543 kcal of the pack.
            packed(
                &["fish", "refined_grains", "vegetables", "sauces"],
                450.0,
                Product {
                    kcal: Some(120.7),
                    ..Product::default()
                },
            ),
            // No pack: a standard portion of fruit, 4 + 68 + 2.7 kcal.
            food(&["fruit"], None),
        ];
        let each: f64 = entries.iter().filter_map(kcal_by_pack).sum();
        assert_eq!(each, 137.0 + 543.0);
        let sum = eaten(&entries);
        assert_eq!(sum.kcal(), each + 74.7);
        // The bowl's grams are those of its kinds, scaled to its energy.
        let bowl = eaten(&entries[1..2]);
        assert_eq!(bowl.kcal(), 543.0);
        assert!((bowl.of_grams() - 543.0).abs() < 1e-9);
    }

    #[test]
    fn food_is_counted_by_standard_portions_and_compared_by_share() {
        let entries = [
            food(&["poultry", "vegetables", "refined_grains"], None),
            food(&["alcohol"], Some(2.0)),
            food(&["made_up"], None),
            Food::default(),
        ];
        let sum = eaten(&entries);
        assert_eq!(
            sum,
            Eaten {
                protein: 40.0,
                carbs: 71.0,
                fat: 6.5,
                fibre: 6.0,
                alcohol: 20.0,
                energy: 642.5,
            }
        );
        assert_eq!(sum.kcal(), 160.0 + 284.0 + 58.5 + 140.0);
        assert_eq!(drinks(&entries), 2.0);
        assert_eq!(drinks(&[food(&["alcohol"], None)]), 1.0);
        let p = profile();
        let mut n = nutrients(&p, &energy(&p).unwrap());
        compare(&mut n, &sum);
        // 160 of 642.5 kcal is 25%: over the aim, which is fine for protein.
        assert_eq!(
            (n[0].eaten, n[0].verdict),
            (Some(25.0), Some(Verdict::OnTrack))
        );
        // Fat at 9% of the energy is far under 30%.
        assert_eq!((n[2].eaten, n[2].verdict), (Some(9.0), Some(Verdict::Off)));
        // 6 g of fibre in 642.5 kcal is 9 per 1000.
        assert_eq!((n[3].eaten, n[3].verdict), (Some(9.0), Some(Verdict::Off)));
        // Nothing eaten: nothing compared.
        let mut blank = nutrients(&p, &energy(&p).unwrap());
        compare(&mut blank, &Eaten::default());
        assert!(blank.iter().all(|n| n.eaten.is_none()));
    }

    #[test]
    fn kinds_are_scored_by_days_a_week() {
        let days = |kind: &str| match kind {
            "vegetables" => 7,
            "fruit" => 1,
            "sweets" => 4,
            "red_meat" => 3,
            _ => 0,
        };
        let checks = kinds(BodyGoal::Maintain, 7, days, 3.0, None);
        let of = |checks: &[KindCheck], kind: &str| {
            checks.iter().find(|k| k.kind == kind).unwrap().clone()
        };
        assert_eq!(of(&checks, "vegetables").verdict, Verdict::OnTrack);
        assert_eq!(
            (of(&checks, "fruit").score, of(&checks, "fruit").verdict),
            (1.4, Verdict::Off)
        );
        // Sweets on 4 days, with 2 fine and 6 scoring nothing: halfway.
        assert_eq!(
            (of(&checks, "sweets").score, of(&checks, "sweets").verdict),
            (5.0, Verdict::Close)
        );
        assert_eq!(of(&checks, "red_meat").score, 10.0);
        assert_eq!(of(&checks, "fried").score, 10.0);
        assert_eq!(
            (
                of(&checks, "alcohol").per_week,
                of(&checks, "alcohol").score
            ),
            (3.0, 10.0)
        );
        // Losing fat halves what is fine of the energy-dense treats.
        let strict = kinds(BodyGoal::LoseFat, 7, days, 3.0, Some(1.0));
        assert_eq!(
            (of(&strict, "sweets").aim, of(&strict, "sweets").score),
            (1.0, 4.0)
        );
        // 3 drinks against a limit of 1: 2 of the 7 over that score nothing.
        assert_eq!(of(&strict, "alcohol").score, 7.1);
        // Half the days logged: the days count double.
        let half = kinds(BodyGoal::Maintain, 7, |k| u32::from(k == "fish"), 0.0, None);
        assert_eq!(of(&half, "fish").per_week, 1.0);
        let fewer = kinds(BodyGoal::Maintain, 4, |k| u32::from(k == "fish"), 0.0, None);
        assert_eq!(
            (of(&fewer, "fish").per_week, of(&fewer, "fish").score),
            (2.0, 8.8)
        );
        assert!(kinds(BodyGoal::Maintain, 0, days, 0.0, None).is_empty());
        // The kinds alone: their scores together.
        assert_eq!(score(&checks, &[], None).map(|s| s.0), Some(59));
        assert_eq!(score(&[], &[], None), None);
    }

    #[test]
    fn a_shake_takes_no_share_of_a_weight() {
        // 100 g of oats with protein powder: the oats are all 100 g, the
        // shake is a shake.
        let oats = Food {
            grams: Some(100.0),
            ..food(&["whole_grains", "protein_supplement"], None)
        };
        assert_eq!(
            portions(&oats),
            vec![("whole_grains", 1.25), ("protein_supplement", 1.0)]
        );
        // Two kinds counted by weight still share it.
        let plate = Food {
            grams: Some(240.0),
            ..food(&["poultry", "vegetables"], None)
        };
        assert_eq!(
            portions(&plate),
            vec![("poultry", 1.0), ("vegetables", 0.8)]
        );
    }

    #[test]
    fn a_day_is_scored_against_its_energy_and_protein() {
        let weighed = |kind: &str, grams: f64| Food {
            grams: Some(grams),
            ..food(&[kind], None)
        };
        // 967 kcal and 101 g of protein, every kind of food in full.
        let day = vec![
            weighed("vegetables", 300.0),
            weighed("fruit", 260.0),
            weighed("whole_grains", 80.0),
            weighed("poultry", 240.0),
            weighed("fish", 120.0),
        ];
        let part = |s: &DayScore, key: &str| s.parts.iter().find(|p| p.key == key).unwrap().clone();
        // On target for both: everything.
        let aims = |kcal, protein| Some(DayAims { kcal, protein });
        let met = day_score(&day, aims(1000.0, 100.0)).unwrap();
        assert_eq!(met.score, 100);
        assert_eq!(part(&met, "energy").detail, "970 of 1000 kcal");
        assert_eq!(part(&met, "protein").detail, "101 of 100 g");
        // Against 2400 kcal and 160 g it is 60% short of the energy, which
        // earns nothing, and has 63% of the protein.
        let short = day_score(&day, aims(2400.0, 160.0)).unwrap();
        assert_eq!(part(&short, "energy").points, 0.0);
        assert_eq!(part(&short, "protein").points, 12.6);
        assert_eq!(short.score, 73);
        // Far over the target loses the energy's points as well.
        let over = day_score(&day, aims(500.0, 100.0)).unwrap();
        assert_eq!(part(&over, "energy").points, 0.0);
        // 30% off is halfway between all and nothing.
        let between = day_score(&day, aims(967.0 / 0.7, 100.0)).unwrap();
        assert_eq!(part(&between, "energy").points, 10.0);
        // Only water: no more than the treats and alcohol left alone.
        let water = day_score(&[food(&["water"], None)], aims(2400.0, 160.0)).unwrap();
        assert_eq!(water.score, 15);
        // Without targets the energy is left out and the rest brought to 100.
        let bare = day_score(&day, None).unwrap();
        assert_eq!(bare.score, 100);
        assert_eq!(bare.parts.len(), 7);
        assert_eq!(day_score(&[Food::default()], aims(2400.0, 160.0)), None);
    }

    #[test]
    fn two_weeks_count_the_protein_and_the_weight() {
        let kind = |score: f64| KindCheck {
            kind: "fruit".into(),
            more: true,
            per_week: 7.0,
            aim: 7.0,
            score,
            verdict: verdict_of(score),
        };
        let p = profile();
        let mut nutrients = nutrients(&p, &energy(&p).unwrap());
        // Unjudged nutrients and no weighings: the kinds alone.
        let (alone, parts) = score(&[kind(10.0), kind(6.0)], &nutrients, None).unwrap();
        assert_eq!((alone, parts.len()), (80, 1));
        assert_eq!(parts[0].detail, "1 of 2 on track");
        // Half the protein aimed for, and a weight off its course.
        nutrients[0].eaten = Some(nutrients[0].aim / 2.0);
        let off = WeightCheck {
            per_week: -0.5,
            aim_low: -0.2,
            aim_high: 0.2,
            weighings: 5,
            verdict: Verdict::Off,
        };
        let (both, parts) = score(&[kind(10.0), kind(6.0)], &nutrients, Some(&off)).unwrap();
        // 40 of 50, 12.5 of 25, 0 of 25.
        assert_eq!(both, 53);
        assert_eq!(parts[2].detail, "−0.5 kg a week, aim −0.2 to 0.2");
        // More protein than aimed for earns no more than all of it.
        nutrients[0].eaten = Some(nutrients[0].aim * 2.0);
        let on = WeightCheck {
            verdict: Verdict::OnTrack,
            ..off
        };
        assert_eq!(
            score(&[kind(10.0)], &nutrients, Some(&on)).map(|s| s.0),
            Some(100)
        );
    }

    #[test]
    fn the_weight_is_a_fitted_line_against_the_goal() {
        // Half a kilogram down a week, from 80.
        let down: Vec<(f64, f64)> = (0..5)
            .map(|i| (f64::from(i) * 7.0, 80.0 - 0.5 * f64::from(i)))
            .collect();
        let lose = weight(BodyGoal::LoseFat, &down).unwrap();
        assert_eq!((lose.per_week, lose.verdict), (-0.5, Verdict::OnTrack));
        assert_eq!((lose.aim_low, lose.aim_high), (-0.8, -0.2));
        assert_eq!(
            weight(BodyGoal::Maintain, &down).unwrap().verdict,
            Verdict::Off
        );
        assert_eq!(
            weight(BodyGoal::BuildMuscle, &down).unwrap().verdict,
            Verdict::Off
        );
        let flat = [(0.0, 80.0), (7.0, 80.1), (14.0, 80.0)];
        assert_eq!(
            weight(BodyGoal::Maintain, &flat).unwrap().verdict,
            Verdict::OnTrack
        );
        assert_eq!(
            weight(BodyGoal::LoseFat, &flat).unwrap().verdict,
            Verdict::Off
        );
        // Too few weighings, or too close together, say nothing.
        assert_eq!(weight(BodyGoal::Maintain, &flat[..2]), None);
        assert_eq!(
            weight(BodyGoal::Maintain, &[(0.0, 80.0), (1.0, 80.0), (2.0, 80.0)]),
            None
        );
    }

    #[test]
    fn advice_names_the_most_pressing_first() {
        let p = Profile {
            goal: BodyGoal::LoseFat,
            ..profile()
        };
        let mut n = nutrients(&p, &energy(&p).unwrap());
        compare(
            &mut n,
            &eaten(&[food(&["refined_grains", "sweets", "fried"], None)]),
        );
        let checks = kinds(
            BodyGoal::LoseFat,
            7,
            |k| if k == "sweets" { 6 } else { 0 },
            0.0,
            None,
        );
        let up = weight(BodyGoal::LoseFat, &[(0.0, 80.0), (7.0, 80.3), (14.0, 80.6)]);
        let said = advice(BodyGoal::LoseFat, up.as_ref(), None, &n, &checks);
        assert_eq!(said.len(), 5);
        assert_eq!(
            said[0],
            "Your weight is going up 0.3 kg a week; to lose fat and keep muscle it should go down 0.2 to 0.8 kg a week. Eat a little less: smaller portions of starches and fewer treats."
        );
        // With the energy known, the weight says how much was eaten: 0.3 kg
        // a week up is 330 kcal a day over what was spent, and the target
        // for losing fat is a fifth under that.
        let e = energy(&p).unwrap();
        let b = balance(&e, up.as_ref().unwrap());
        assert_eq!(b.eaten, round_to(e.spent + 330.0, 10.0));
        assert_eq!(b.over, round_to(b.eaten - e.target, 10.0));
        assert!(b.over > 500.0 && b.margin == 140.0 && b.verdict == Verdict::Off);
        let said = advice(BodyGoal::LoseFat, up.as_ref(), Some(&b), &n, &checks);
        assert!(
            said[0].ends_with(
                "Eat about 500 kcal a day less: smaller portions of starches and fewer treats."
            ),
            "{}",
            said[0]
        );
        assert!(
            said[1].starts_with("Protein gives about 7% of your energy; aim for about 29%."),
            "{}",
            said[1]
        );
        assert!(said.iter().all(|s| !s.contains("Red meat")));
        // The week's worst kinds first, as something to do: no
        // vegetables at all is further off than sweets on six days.
        assert_eq!(
            week_changes(&checks)[0],
            "Add vegetables to a meal: vegetables on 0 days a week, aim for every day."
        );
        let down: Vec<KindCheck> = checks.iter().filter(|k| !k.more).cloned().collect();
        assert_eq!(
            week_changes(&down)[0],
            "Swap the sweets for fruit or yoghurt: sweets and desserts on 6 days a week, 1 day a week at most."
        );
        // A weight course makes a usual day kilocalories: at 120% of usual
        // the day ends a fifth over what is usually eaten.
        let (so_far, ends, kcal, verdict) = pace(900.0, Some(900.0), Some(1500.0), Some(&b));
        assert_eq!((so_far, ends), (Some(60.0), Some(120.0)));
        assert_eq!(kcal, Some(round_to(1.2 * b.eaten, 50.0)));
        assert_eq!(verdict, Some(Verdict::Off));
        assert_eq!(pace(900.0, None, None, None), (None, None, None, None));
        // Nothing off: nothing to say.
        assert!(advice(BodyGoal::Maintain, None, None, &[], &[]).is_empty());
    }
}
