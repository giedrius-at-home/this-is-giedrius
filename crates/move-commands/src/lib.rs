//! Move's commands by name (all start with `move_`), with their arguments
//! as the UI sends them, for the server, the devserver and the desktop app
//! in local mode. The names are in `names.rs`, the one list of them: the
//! desktop app's build script allows the same list.
//!
//! [`run`] answers [`PLAIN`] from Move's file alone. [`Parts::run`] answers
//! [`ASKS_A_MODEL`] too, with Mistral (the key where the command runs) and
//! Open Food Facts; the server and the desktop app give it theirs. The
//! [`SERVER_ONLY`] commands stay the server's.

use std::time::Duration;

use move_core::Service;
use serde_json::Value;
use this_is_giedrius_ai::Assistant;
use this_is_giedrius_mistral::Mistral;

mod names;

pub use names::{ASKS_A_MODEL, PLAIN, SERVER_ONLY};

/// Whether `cmd` is one of Move's commands, in any of the lists.
pub fn is_move(cmd: &str) -> bool {
    PLAIN.contains(&cmd) || ASKS_A_MODEL.contains(&cmd) || SERVER_ONLY.contains(&cmd)
}

fn ok<T: serde::Serialize>(result: Result<T, String>) -> Result<Value, String> {
    result.and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string()))
}

/// The command argument `name`, as Tauri would pass it.
fn arg<T: serde::de::DeserializeOwned>(mut args: Value, name: &str) -> Result<T, String> {
    serde_json::from_value(args.get_mut(name).map(Value::take).unwrap_or(Value::Null))
        .map_err(|e| e.to_string())
}

/// Run `cmd`, one of [`PLAIN`]; `None` when it is not one of these.
pub fn run(service: &Service, cmd: &str, args: Value) -> Option<Result<Value, String>> {
    let text = |name: &str| arg::<String>(args.clone(), name);
    Some(match cmd {
        "move_today" => text("date").and_then(|d| ok(service.today(&d))),
        "move_settings" => ok(service.settings()),
        "move_save_settings" => arg(args, "settings").and_then(|s| ok(service.save_settings(s))),
        "move_layout" => ok(service.layout()),
        "move_save_layout" => arg(args, "layout").and_then(|l| ok(service.save_layout(l))),
        "move_workouts" => ok(service.workouts(120)),
        "move_save_exercise" => arg(args, "draft").and_then(|d| ok(service.save_exercise(d))),
        "move_delete_exercise" => text("id").and_then(|id| ok(service.delete_exercise(&id))),
        "move_save_workout" => text("date")
            .and_then(|date| ok(service.save_workout(&date, &text("title")?, &text("note")?))),
        "move_save_session" => arg(args, "session").and_then(|s| ok(service.save_session(s))),
        "move_delete_workout" => text("id").and_then(|id| ok(service.delete_workout(&id))),
        "move_exercises" => ok(service.known_exercises()),
        "move_exercise_history" => {
            text("name").and_then(|name| ok(service.exercise_history(&name)))
        }
        "move_food_day" => text("date").and_then(|d| ok(service.food_day(&d))),
        "move_save_food" => arg(args, "food").and_then(|f| ok(service.save_food(f))),
        "move_delete_food" => text("id").and_then(|id| ok(service.delete_food(&id))),
        "move_day_pace" => text("date").and_then(|d| {
            let hour: u8 = arg(args.clone(), "hour")?;
            ok(service.day_pace(&d, hour))
        }),
        "move_next_meal" => text("date").and_then(|d| {
            let hour: u8 = arg(args.clone(), "hour")?;
            ok(service.next_meal(&d, hour))
        }),
        "move_nutrition" => text("date").and_then(|d| ok(service.nutrition(&d))),
        "move_body" => ok(service.body()),
        "move_save_measurements" => {
            arg(args, "draft").and_then(|d| ok(service.save_measurements(d)))
        }
        "move_delete_measurement" => text("id").and_then(|id| ok(service.delete_measurement(&id))),
        "move_add_photo" => text("date").and_then(|date| {
            let picture = arg(args.clone(), "picture")?;
            ok(service.add_photo(&date, &text("pose")?, &picture))
        }),
        "move_photo" => text("id").and_then(|id| ok(service.photo(&id))),
        "move_delete_photo" => text("id").and_then(|id| ok(service.delete_photo(&id))),
        "move_save_scan" => arg(args.clone(), "scan").and_then(|scan| {
            let sheet: Option<move_types::Picture> = arg(args, "sheet")?;
            ok(service.save_scan(scan, sheet.as_ref()))
        }),
        "move_delete_scan" => text("id").and_then(|id| ok(service.delete_scan(&id))),
        "move_log_dish" => text("name")
            .and_then(|name| ok(service.log_dish(&name, &text("date")?, &text("meal")?))),
        "move_watch" => text("date").and_then(|d| ok(service.watch(84, &d))),
        _ => return None,
    })
}

/// Where RIVM's food tables are looked for: `food-tables/` beside Move's
/// data. The files are the owner's own download (RIVM gives them under
/// its conditions of use), so they are never part of the program.
pub fn food_tables_dir() -> Result<std::path::PathBuf, String> {
    let db = db_path()?;
    Ok(db
        .parent()
        .map_or_else(|| "food-tables".into(), |dir| dir.join("food-tables")))
}

/// Reads the food tables when they are new or changed, and says so.
pub fn load_food_tables(service: &Service) {
    match food_tables_dir().and_then(|dir| service.load_food_tables(&dir)) {
        Ok(Some((foods, measures))) => {
            eprintln!("move: food tables read, {foods} foods and {measures} portion sizes");
        }
        Ok(None) => {}
        Err(why) => eprintln!("move: food tables not read ({why})"),
    }
}

/// Tell Move the days without a gym as Money's events (`finance`) have them
/// now, and what the owner says they can and cannot do, so a change to
/// either shows in Move at once. Called before Move
/// is asked anything; days that cannot be read are none, and Move answers.
pub fn follow_events(moves: &Service, finance: &this_is_giedrius_core::service::Service) {
    let days = finance
        .other_days()
        .inspect_err(|why| eprintln!("move: the events' days could not be read ({why})"))
        .unwrap_or_default();
    moves.set_can_do(finance.can_do());
    moves.set_gym_rest(
        days.into_iter()
            .filter(|d| d.no_gym)
            .map(|d| move_core::GymRest {
                event: d.name,
                from: d.from,
                to: d.to,
            })
            .collect(),
    );
}

/// Where Move keeps its data: `MOVE_DB`, or `move.sqlite3` in the
/// application's data folder (on the Mac, beside the ledger).
pub fn db_path() -> Result<std::path::PathBuf, String> {
    match std::env::var_os("MOVE_DB") {
        Some(path) => Ok(path.into()),
        None => this_is_giedrius_storage::data_dir()
            .map(|dir| dir.join("move.sqlite3"))
            .map_err(|e| e.to_string()),
    }
}

/// Reading a scan sheet's picture.
pub const SCAN_TIMEOUT: Duration = Duration::from_secs(90);
/// Reading what the owner typed (food to sort, a gym session): a short
/// answer, and the owner waits.
pub const TEXT_TIMEOUT: Duration = Duration::from_secs(30);
/// Mistral searching the web for what a food gives: several pages read,
/// in the background.
pub const SEARCH_TIMEOUT: Duration = Duration::from_secs(90);
/// The foods without a product are looked up this often, a few each time
/// ([`move_core::products::MATCH`]), so a long backlog is worked off
/// without leaning on the search.
pub const MATCH_EVERY: Duration = Duration::from_secs(120);
/// Open Food Facts answering a search.
const LOOKUP_TIMEOUT: Duration = Duration::from_secs(12);
/// Its answer is a few products; anything longer is not one.
const LOOKUP_REPLY: usize = 1 << 20;
/// Who asks: the app by a plain name, with nothing of the owner in it.
const LOOKUP_AGENT: &str = concat!(
    "MoveFoodLog/",
    env!("CARGO_PKG_VERSION"),
    " (personal food log)"
);
/// The payments of this many days say where the owner shops for food.
const SHOP_DAYS: i64 = 180;
/// The shops named to the model, at most.
const SHOPS_NAMED: usize = 4;
/// What the owner is told when no Mistral key is saved where this runs.
pub const NO_KEY: &str = "Save the Mistral key first (Settings → General → AI).";

/// What Move's model and web commands need besides Move's file: Money's
/// ledger (the shops the owner pays at) and the assistant that holds the
/// Mistral key where the command runs.
#[derive(Debug)]
pub struct Parts<'a> {
    pub moves: &'a Service,
    pub finance: &'a this_is_giedrius_core::service::Service,
    pub assistant: &'a Assistant,
}

impl Parts<'_> {
    /// Run `cmd`, one of [`PLAIN`] or [`ASKS_A_MODEL`]; `None` when it is
    /// neither. A food saved is sorted and its product looked for at once
    /// (the web, for what no database has, waits for [`Parts::tick`]); when
    /// that fails the entry is saved all the same.
    pub fn run(&self, cmd: &str, args: Value) -> Option<Result<Value, String>> {
        let done = match cmd {
            "move_read_scan" => arg(args, "picture").and_then(|p| ok(self.read_scan(&p))),
            "move_sort_foods" => ok(self.sort_now()),
            "move_meal_advice" => arg::<String>(args.clone(), "date")
                .and_then(|date| ok(self.meal_advice(&date, arg(args, "hour")?))),
            "move_find_products" => {
                arg::<String>(args, "query").and_then(|q| ok(self.find_products(&q)))
            }
            "move_log_session" => arg(args, "answers").and_then(|a| ok(self.log_session(&a))),
            _ => run(self.moves, cmd, args)?,
        };
        if cmd == "move_save_food"
            && done.is_ok()
            && let Err(why) = self.sort_foods().and_then(|_| self.match_products())
        {
            eprintln!("move: {why}");
        }
        Some(done)
    }

    /// The work that waits, done every [`MATCH_EVERY`]: new or changed food
    /// tables read, then (with a Mistral key) the foods named in English and
    /// their products found.
    pub fn tick(&self) {
        load_food_tables(self.moves);
        if self.assistant.mistral(TEXT_TIMEOUT).is_err() {
            return;
        }
        for _ in 0..40 {
            match self.english_foods() {
                Ok(0) => break,
                Ok(named) => eprintln!("move: {named} foods named in English"),
                Err(why) => {
                    eprintln!("move: {why}");
                    break;
                }
            }
        }
        for _ in 0..40 {
            match self.weigh_foods() {
                Ok(0) => break,
                Ok(asked) => eprintln!("move: {asked} foods without a weight looked at"),
                Err(why) => {
                    eprintln!("move: {why}");
                    break;
                }
            }
        }
        match self.find_figures() {
            Ok(0) => {}
            Ok(matched) => eprintln!("move: {matched} foods got their product"),
            Err(why) => eprintln!("move: {why}"),
        }
    }

    /// "Sort now": everything that waits, a batch at a time (also the
    /// entries from before lines were split), then what was named before
    /// names were English, then the products of the newest. How many
    /// names were sorted.
    pub fn sort_now(&self) -> Result<u32, String> {
        let mut done = 0;
        for _ in 0..40 {
            match self.sort_foods()? {
                0 => break,
                n => done += n,
            }
        }
        for _ in 0..40 {
            match self.english_foods() {
                Ok(0) => break,
                Ok(_) => {}
                Err(why) => {
                    eprintln!("move: {why}");
                    break;
                }
            }
        }
        if let Err(why) = self.find_figures() {
            eprintln!("move: {why}");
        }
        Ok(done)
    }

    fn client(&self, timeout: Duration) -> Result<Mistral, String> {
        self.assistant
            .mistral(timeout)
            .map_err(|_| NO_KEY.to_owned())
    }

    /// One question to Mistral about text the owner typed in Move; `what`
    /// names the thing that failed ("The food could not be sorted").
    pub fn ask(
        &self,
        system: &str,
        what: &str,
        model: &str,
        prompt: &str,
        temperature: f64,
    ) -> Result<String, String> {
        self.client(TEXT_TIMEOUT)?
            .attempts(2)
            .chat_json(model, Some(system), prompt, temperature)
            .map_err(|e| format!("{what}: {}", this_is_giedrius_mistral::message(&e)))
    }

    /// The figures on a scan sheet's picture, read by Mistral's vision
    /// model, for the owner to check. Nothing is saved here.
    pub fn read_scan(&self, picture: &move_types::Picture) -> Result<move_types::Scan, String> {
        let (bytes, extension) = Service::decode(picture)?;
        let mime = match extension {
            "png" => "image/png",
            "webp" => "image/webp",
            _ => "image/jpeg",
        };
        let answer = self
            .client(SCAN_TIMEOUT)?
            .chat_json_image(
                &self.moves.settings()?.scan_model,
                Some(move_core::scan::SYSTEM),
                &move_core::scan::prompt(),
                mime,
                &bytes,
            )
            .map_err(|e| {
                format!(
                    "The scan could not be read: {}",
                    this_is_giedrius_mistral::message(&e)
                )
            })?;
        move_core::scan::parse(&answer)
    }

    /// Sort the food entries that wait into kinds; how many names were
    /// sorted.
    pub fn sort_foods(&self) -> Result<u32, String> {
        self.moves.sort_waiting_foods(|model, prompt| {
            self.ask(
                move_core::food::SYSTEM,
                "The food could not be sorted",
                model,
                prompt,
                0.0,
            )
        })
    }

    /// The nutritionist's sentence and ideas for what to have next: Mistral
    /// is told the day's figures and names foods; what they give is worked
    /// out from the food table, not by the model.
    pub fn meal_advice(&self, date: &str, hour: u8) -> Result<move_types::MealAdvice, String> {
        self.moves
            .meal_advice(date, hour, |system, model, prompt, temperature| {
                self.ask(
                    system,
                    "The nutritionist could not be asked",
                    model,
                    prompt,
                    temperature,
                )
            })
    }

    /// Say what the foods without a weight usually weigh, a batch a call;
    /// how many were asked about.
    pub fn weigh_foods(&self) -> Result<u32, String> {
        self.moves.weigh_waiting_foods(|model, prompt| {
            self.ask(
                move_core::food::WEIGH_SYSTEM,
                "The foods could not be weighed",
                model,
                prompt,
                0.0,
            )
        })
    }

    /// Give the foods logged before names were English their English names,
    /// a batch of names a call; how many were looked at.
    pub fn english_foods(&self) -> Result<u32, String> {
        self.moves.english_waiting_foods(|model, prompt| {
            self.ask(
                move_core::food::ENGLISH_SYSTEM,
                "The foods could not be named in English",
                model,
                prompt,
                0.0,
            )
        })
    }

    /// The food shops the owner goes to, by Money's payments of the last
    /// half year, the most visited first. None when the ledger cannot be
    /// read: the products are then picked without knowing.
    fn food_shops(&self) -> Vec<&'static str> {
        let paid = self.finance.payees(SHOP_DAYS).unwrap_or_else(|why| {
            eprintln!("move: the shops could not be read from Money: {why}");
            Vec::new()
        });
        move_core::products::shops_visited(&paid)
            .into_iter()
            .take(SHOPS_NAMED)
            .map(|shop| shop.name)
            .collect()
    }

    /// Look for the product of the foods that have none yet: a search of
    /// Open Food Facts each, and Mistral picking among what was found. How
    /// many foods got a product.
    pub fn match_products(&self) -> Result<u32, String> {
        let visited = self.food_shops();
        self.moves
            .match_waiting_products(&visited, open_food_facts, |model, prompt| {
                self.ask(
                    move_core::products::PICK_SYSTEM,
                    "The products could not be picked",
                    model,
                    prompt,
                    0.0,
                )
            })
    }

    /// Look up on the web what the foods no database had give: Mistral with
    /// its web search, or its own estimate when the search cannot be used
    /// (a model or a plan without it). How many foods got figures.
    pub fn estimate_foods(&self) -> Result<u32, String> {
        use move_core::products::ESTIMATE_SYSTEM;
        self.moves.estimate_waiting_foods(|model, prompt| {
            let searched = self.client(SEARCH_TIMEOUT).and_then(|client| {
                client
                    .attempts(1)
                    .search(model, Some(ESTIMATE_SYSTEM), prompt, 0.0)
                    .map_err(|e| this_is_giedrius_mistral::message(&e))
            });
            searched.or_else(|why| {
                eprintln!("move: no web search, estimating without ({why})");
                self.ask(
                    ESTIMATE_SYSTEM,
                    "The foods could not be estimated",
                    model,
                    prompt,
                    0.0,
                )
            })
        })
    }

    /// A product for the foods that have none: the databases first, then
    /// the web for what they did not have. How many foods got one.
    pub fn find_figures(&self) -> Result<u32, String> {
        let matched = self.match_products()?;
        Ok(matched + self.estimate_foods()?)
    }

    /// Products for the owner to pick from: those picked before first, then
    /// what Open Food Facts finds. When it cannot be reached, the ones
    /// picked before still answer.
    pub fn find_products(&self, text: &str) -> Result<Vec<move_types::Product>, String> {
        let query = move_core::products::off_query(text)
            .ok_or("Write the food to look up first, two letters at least.")?;
        let mut found = self.moves.known_products(text)?;
        match open_food_facts(&query) {
            Ok(more) => {
                for product in more {
                    if !found
                        .iter()
                        .any(|f| f.source == product.source && f.code == product.code)
                    {
                        found.push(product);
                    }
                }
            }
            Err(why) if found.is_empty() => return Err(why),
            Err(why) => eprintln!("move: {why}"),
        }
        Ok(found)
    }

    /// Log a gym session from the owner's answers, read by Mistral.
    pub fn log_session(
        &self,
        answers: &move_types::SessionAnswers,
    ) -> Result<move_types::Workout, String> {
        self.moves.log_session(answers, |model, prompt| {
            self.ask(
                move_core::session::SYSTEM,
                "The session could not be read",
                model,
                prompt,
                0.0,
            )
        })
    }
}

/// The products sold in the Netherlands that Open Food Facts finds for
/// `query` (already in its search's form). Only the query is sent.
pub fn open_food_facts(query: &str) -> Result<Vec<move_types::Product>, String> {
    use std::io::Read;
    const UNREACHABLE: &str = "Open Food Facts could not be reached.";
    let url = reqwest::Url::parse_with_params(
        move_core::products::OFF_SEARCH,
        &[
            ("q", query),
            ("langs", "nl,en"),
            ("page_size", &move_core::products::FOUND.to_string()),
            ("fields", move_core::products::OFF_FIELDS),
        ],
    )
    .map_err(|_| "The search could not be built.".to_owned())?;
    let response = reqwest::blocking::Client::builder()
        .timeout(LOOKUP_TIMEOUT)
        .user_agent(LOOKUP_AGENT)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| UNREACHABLE.to_owned())?
        .get(url)
        .send()
        .map_err(|_| UNREACHABLE.to_owned())?;
    if !response.status().is_success() {
        return Err(format!("Open Food Facts answered {}.", response.status()));
    }
    let mut bytes = Vec::new();
    response
        .take(LOOKUP_REPLY as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| UNREACHABLE.to_owned())?;
    if bytes.len() > LOOKUP_REPLY {
        return Err("Open Food Facts' answer was too long.".into());
    }
    move_core::products::parse_off(&String::from_utf8_lossy(&bytes))
}

#[cfg(test)]
mod tests;
