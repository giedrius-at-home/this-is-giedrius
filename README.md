# This is Giedrius

One repository and one app for the owner's own tools, written in Rust
(Tauri 2 + Leptos). The app opens on a home screen that picks one of:

- **My day**: your calendar a day at a time, with what every other app has
  for that day. See [My day](#my-day).
- **Money**: the personal finance app this repository started as. Most of
  this file is about it.
- **Move**: the gym, food and drink, and body log. See [Move](#move).
- **Learn**: the owner's courses towards ML and data infrastructure. See
  [Learn](#learn).

**Settings** is not one of them: the button at the foot of the rail opens it
(on a phone, the one in the app's header), and there is one for all of them, sorted by what is set up and not by app
(`app/ui/src/settings.rs`): Banks (with closing a month, the import and the
status), Keys (every key, password and token), AI, Notifications,
Connections (Google Calendar, the phone and watch, Claude), Money, App and
Design system. What an app plans with (budgets, Move's plan) stays in the app.

All are the same build: one server, one web app, one Mac app, behind one
login at giedriusathome.com (`/#day`, `/#money`, `/#move` and `/#learn` open an app
directly; the black rail (a bottom bar on a phone) switches between them, and on a wide
window opens a second page beside the first, and tabs over the page keep
several places at hand). That is the only address; the
app would also open Money or Move straight away on a hostname that starts
with `money.` or `move.`, but none is set up.

The app opens with a film of your own year: a line writes the G of the logo
across a land made of your days, spending, steps and lessons. It is winter
there when it is winter here, and it rains when it rains (Open-Meteo; only
the town's name and position are sent). The whole film plays the first time on a
device, a few seconds of it every time the app opens or reloads after that,
in any app, and Skip or Escape ends it. Settings → App → Opening makes it once
a day (on the home screen) or never, plays it, and sets the town.

## Money

Local-first personal finance app for macOS.
Everything runs on this Mac: data lives in one SQLite file, the window uses
macOS Liquid Glass, and updates arrive as signed GitHub releases the app
checks for itself. The screens follow the web finance UI
(finance.giedriusathome.com, `personal-site`): same sections, Tailwind classes,
and the Python service's logic ported to Rust.

The look is its own: a black rail of icons, the page as one rounded panel,
white cards with one in colour, blue and pink, light by default or dark
(Settings → App → Look, kept on the device),
Atkinson Hyperlegible Next and Okabe–Ito chart colours. Every shared piece,
and the research behind the rules, is shown in Settings → Design system
(`app/ui/src/pages/design.rs`). A screen reuses a piece from `app/ui/src/ds`;
one that is missing is added there first (`app/ui/AGENTS.md` has the rule).

Design: [docs/specs/2026-10-26-finance-assistant-rust-design.md](docs/specs/2026-10-26-finance-assistant-rust-design.md)

## Layout

Where to change what, and how: `AGENTS.md` here and in each big folder.

| Path | What |
|---|---|
| `crates/types` | Domain types shared by the backend and the UI |
| `crates/storage` | SQLite schema, ledger import and the ledger queries |
| `crates/core` | Finance logic: the canonical model, every report and every write (the Python service's port) |
| `crates/secrets` | Secrets in owner-only files (`Finance/secrets/`, 0600), zeroizing in memory |
| `crates/bank` | Enable Banking client (RS256 application token), consents in the secret store, one sync at a time |
| `crates/timesfm` | TimesFM 3.0 inference (ndarray; Accelerate on macOS) for the forecasts |
| `crates/ai` | Category suggestions on Mistral or Jev (TypeSafe), plus merchant research |
| `crates/mistral` | Mistral AI client (EU): chat, embeddings, Voxtral speech |
| `crates/notify` | Daily spending email (SMTP), Web Push, and Gisel's Mistral writer and voice |
| `crates/migrate` | One-off copy of the data from `laptopthree` |
| `crates/move-types` | Move's types, shared by its service and the UI |
| `crates/move-core` | Move: its own SQLite file, the reminders, scan reading, the watch data the phone sends |
| `crates/learn-types` | Learn's types: the map, a lesson's steps and questions, a build |
| `crates/learn-content` | Learn's courses: the lessons' text, their figures (pure Rust that draws SVG), the builds. `README.md` there says how one is written |
| `crates/learn-core` | Learn: its own SQLite file with what was reached, the answers, the review dates, the builds' milestones and measurements; and the tutor (`src/tutor`): the route and the gaps by rules, the hint ladder, the output filter, the tools' interface |
| `crates/calendar-types` | Calendar's types: the calendars, their roles, the entries, the weather |
| `crates/calendar-core` | Calendar: its own SQLite file (`calendar.sqlite3`) with the calendars, their roles, the entries read and the owner's note of what they can and cannot do |
| `crates/calendar-commands` | Calendar's Google client, the sign-in, the sync every five minutes, the weather (Open-Meteo) and the commands |
| `learn/` | What a course is done with outside the app: the labs' files and each build's starter crate with its tests (not part of the workspace) |
| `app/src-tauri` | The macOS app ("This is Giedrius"): window, glass, commands, updater |
| `app/ui` | Leptos screens (compiled to WASM by Trunk; Tailwind 4 through Trunk): the home screen, Money, My day in `src/day`, Move in `src/moves` and Learn in `src/learn`, the opening in `src/opening`; `src/shell.rs` is the frame every app shares |
| `app/devserver` | Development only: serves the UI and commands over loopback |

## Setup

```bash
brew install rustup trunk cargo-binstall
rustup-init -y   # the toolchain itself comes from rust-toolchain.toml
cargo binstall -y tauri-cli@2.12.4
```

## Copy the data from laptopthree

Reads over SSH on the home network, writes nothing on the server, and checks
every account's postings and sums against MariaDB before replacing the local
database (the previous file is kept as `finance.sqlite3.before-migrate`).

```bash
cargo run --release -p this-is-giedrius-migrate
```

## Run

```bash
cd app/src-tauri && cargo tauri dev           # app with hot reload
cd app/src-tauri && cargo tauri build --bundles app   # needs the signing key, see below
```

To look at the UI in a browser against the real data:

```bash
(cd app/ui && trunk build) && cargo run --release -p this-is-giedrius-devserver -- app/ui/dist 1430
```

The development server writes too. Point it at a copy, never the real file,
when trying edits: `DEV_DB=/path/to/copy.sqlite3 cargo run --release -p this-is-giedrius-devserver …`.
With `DEV_DB` set and no `CALENDAR_DB`, Calendar's file is `calendar.sqlite3`
beside the copy: to see calendar entries on a copy, copy `calendar.sqlite3` beside it too.

Before the first write of each session the app saves a copy of the database
to `~/Library/Application Support/this-is-giedrius/backups/` (the last ten are kept).

### Editing beside the page

What is edited opens in the side panel (`SidePanel` in `app/ui/src/ds/side.rs`,
laid out in `app/ui/styles/side.css`), not in a box over the page: the page
stays in use, "Enlarge" gives the panel the whole window, and what is typed
stays while something else is looked at, also on another tab of the same app
(`Pages` keeps the tab the panel belongs to). From 1024 px the page makes room
for it, from 640 px it lies over the right of the page, and on a phone it fills
the screen. Escape leaves a field first, then closes the panel. `Popup` is for
what only shows something: Food's figures, the voice brief, "Measuring day".

## Bank sync

Banks sync straight from Enable Banking, replacing the old importer and
Firefly. Set up once in Settings:

1. **Application key** (Keys → Enable Banking): the Enable Banking application id and its `.pem`
   private key. Both go to the secret store (owner-only files).
2. **Consents** (Banks): "Use saved consents", beside the key, takes over the consents the old
   importer saved on this Mac, with their run history. To connect a bank or
   renew an expiring consent, use "Connect or renew": approve in the browser,
   paste the address the bank returns to (registered redirect, default
   `https://localhost:8444/eb-callback`; the page need not load), then map
   each shared account onto a ledger account. Every ledger account the old
   consent filled must stay mapped. Each bank shows when its consent ends.

While the app is open it checks every 15 minutes and syncs each bank once a
day (hourly retries after a failure, six hours after a rate limit). Each sync
downloads the last 30 days, writes booked transactions it has not seen (by the
bank's entry reference) and flags closed months that received late ones. A month
closed before its last day asks where later transactions count: in the next
month, and it stays closed, or in the same one, flagged once it is over.

## Forecasts

Daily spending, group month-end totals and the three-month outlook use
TimesFM 3.0 when its weights are on this Mac (Hugging Face cache, or
Settings → AI → Forecast model downloads them to
`~/Library/Application Support/this-is-giedrius/models/timesfm-3.0/`). Each method is
backtested against the old service's simple forecast on recent history and
kept only where it wins. Screens never wait: they show the simple forecast
until a background run (a few seconds, ~1.4 GB while it runs) has cached
TimesFM's answers for the current data.

## Suggestions, alerts and email

All off until switched on in Settings:

- **AI suggestions**: Mistral (EU-hosted) or Jev (TypeSafe) proposes categories
  for new transactions after each sync; proposals at 0.90 or more are applied
  automatically when that is on. Both keys live in the secret store
  (`mistral-api-key`, `typesafe-api-key`); nothing runs a model locally.
- **Notifications**: goal alerts as macOS notifications.
- **Daily spending email** at 20:00 over SMTP (password in the secret store),
  with a "Send test" button; Gisel's opening lines are written by Mistral.
- **Gisel's daily voice brief**: at the chosen hour (08:00 by default) the
  server takes the state, every summary Money and Move have at that moment
  (groups, plans, goals, events, forecasts, gym, food, body, watch, lessons; never a
  transaction or an account), and Mistral writes a short script on how you are
  doing against your plans. It picks its own focus and sees its last five
  scripts, so the days differ. Voxtral speaks it, and the phone gets a push that
  opens the player on Overview. Every number Gisel says is checked against
  the facts; otherwise fixed words are used. Events on now or just over are
  told with their name, cost and the optional note you wrote on them ("my mom
  visited, I paid for nearly everything"), and are never roasted. Limits are
  taken as your own choice: a low one is never called too small, only going
  ahead of it is a problem, and days without spending are praised. "About
  you" (Settings → Notifications → Daily voice brief) is background in your own
  words for the brief, the daily email and Move's newsletter; next to it they
  read what an everyday day costs you at home and away, worked out each day
  from the last half year. With "Also send it on Telegram",
  the brief also arrives as a Telegram voice message from the speaker's own
  bot: make one bot each for Gisel and Rafael with @BotFather, paste the
  tokens in the brief card (stored as `telegram-bot-gisel` and
  `telegram-bot-rafael` in the secret store), send each bot a message, and
  press Test; the chat (and your first name, which the persona calls you
  by) is found and saved from that message. The tone takes turns by day:
  mean but loving one day, full savage the next, loud cheering when the
  habits improve. With "Send a GIF after it", the persona also picks a
  reaction GIF for the day, found on GIPHY (rating R) with the key stored
  as `giphy-api-key`.

## Move

What the owner eats, drinks, lifts and measures, typed in their own words
(on the phone, between sets). Its data is separate from the ledger: `move.sqlite3`
and the pictures in `move-photos/`, beside `finance.sqlite3` on the server.
Move runs on the server only; the Mac app shows it when it is a window onto
the server (`app/server/README.md`).

- **Edit layout**: Move's tabs and panels are arranged as Money's are: a
  panel is a block that is dragged where it should stand and sized by its
  corner (arrow keys on its grip do both), folded, removed or dropped on
  another tab; a tab is moved, hidden or added. A computer and a phone each
  keep their own arrangement. It is the same code
  (`app/ui/src/layout`). An app lists its tabs and panels in one `App`
  (`MONEY` in `src/pages/mod.rs`, `MOVE` in `src/moves/mod.rs`); Move's layout
  is kept in `move.sqlite3`.
- **Gym**: the day's session is logged while it happens, by taps. Pick
  the kind of session and last time's session of that kind is laid out:
  one line for each exercise. A tap on "Set 1" logs the next set and the
  tick logs all that are left, saved at once. A tap on the name opens the
  side panel with every set filled in from last time: repetitions, kilograms or
  time, by steps or typed over, and a weight changed for one set changes
  it for the sets after it. "All sets done" saves them; "Keep for later"
  keeps them as the plan. "Add an exercise" lists those done before; any
  new name can be typed. An exercise is one line, planned or done, so
  nothing shows twice. The session can instead be described in the
  owner's own words ("pull ups 3x8 with 40 kg help, curls 3x12 at 12.5,
  plank 3x45 s, 10 min on the bike"): a Mistral model turns that into
  exercises and sets (keeping the names of exercises done before). An
  exercise counts by time (a plank, a run: "3 × 45 s", with extra
  kilograms if any were carried) or by repetitions. The kilograms then
  count as weight lifted, as help (assisted pull-ups: "3 × 8 @ 40 kg
  help", where less is better) or not at all
  (body weight). Progress per exercise, and visits a week against the plan.
- **Food & drink**: what was eaten, as two fields: the food
  ("Chocolate") and its amount ("9 g", "250 ml", "2", "1½ slices",
  "1/2 cup", "2 theelepels"), and the day's list shows them as two
  columns. A whole line typed into the
  food field ("9g of chocolate, chicken curry with rice and a beer") is
  taken too. A Mistral model (the key from
  Settings → Keys) cuts each line into its foods: a name
  ("Chocolate"), the amount as written (9 g), what it weighs when the
  amount is a count ("2 eggs": the model's estimate of the grams), the
  dish it belongs to ("Chicken curry": chicken, rice, sauce) and its
  kinds of food. The typed line is kept in the database and no longer
  shown. There are 27 kinds in six groups (plants, protein foods,
  starches, fats and sauces, treats, drinks). Only the entry's text is
  sent, a food eaten before is not sent again, and the owner can put the
  amount, the unit and the kinds right by hand; without a key entries are
  kept and wait ("Cut them now").
  A dish that is described ("a sandwich with cheese, ham and avocado") is
  cut into its bread and fillings, each weighed by a usual Dutch portion;
  a chain's item stays whole under the chain's name. A food logged
  without an amount always has a usual portion's weight, shown as "about
  60 g", and foods saved before that are weighed the same way in the
  background. An amount over 250 g of sauce or 100 g of oil is what the
  jar holds, and is not taken.
  The screen is a dashboard (`app/ui/src/moves/dash.rs`): at the top the
  day's energy, protein, carbohydrates, fat and fibre as rings against
  their targets, with what is left or over, and how much of the energy
  stands on a pack or the food table at a written amount; under them a
  tile for each section (the meals, what to have next, the score, the
  pace, the goal, the two weeks) with its main figure. A tile opens its
  section over the page (the meals, where foods are changed, beside it), and the rings open which foods gave the most of
  each. A portion is a standard serving
  of a kind (`PORTIONS` in `crates/move-core/src/nutrition.rs`): a food
  with a weight counts by it (shared between its kinds, but not with a
  shake, which is never counted by weight), anything else as one. The day shows its
  score as a ring, each part of the score as a bar against its aim, the
  portions by group and by kind, and where the energy comes from; the
  last two weeks show the energy and protein a day against their targets,
  the score a day, the portions a day by group, a
  kinds × days grid and what is eaten most. The day score (0 to 100) is
  the app's own index, built like the diet quality indexes but not one of
  them, with the day held against the goal's targets: energy 20 (all
  within a tenth of the target, none from half off it, under or over),
  protein 20 (by the gram against the target), vegetables 15 (two
  portions), fruit 10 (two), whole grains 10 (one), beans, nuts or fish
  10 (one), treats kept down 10 (none left at two portions), alcohol kept
  down 5 (all at one drink, none at three). Without the body's figures
  there are no targets: the energy is left out, three portions of protein
  foods stand in for the grams, and the rest is brought to 100. Today, until nine in the evening, the ring reads
  "so far" and is not judged as a whole day. Alcohol is counted in standard drinks (about
  10 g of alcohol each; estimated when left empty) with a weekly limit.
  Every food is looked up as what it is by itself (retrieval, then a
  choice): the cut also gives what to search a Dutch shop for
  ("Pindakaas"; nothing for a dish cooked at home), the server finds
  candidates, and the model says which of them is the food, or none: it
  only chooses, and every figure is the source's own. The candidates come
  from two places. The Dutch food table (NEVO-online, RIVM) has the food
  in general, "Ei kippen- gekookt", found by its Dutch or English name or
  a synonym; Open Food Facts (openfoodfacts.org, under the Open Database
  License) has single packs, searched among products sold in the
  Netherlands. A food that names no brand takes the table's food when
  one fits, a pack only when the brand is named or the table has nothing.
  Six foods are looked up at a time, after a save and every two minutes,
  so a backlog fills slowly. A food with a product takes its energy,
  protein, carbohydrates, fat and fibre from it per 100 g and its weight.
  A count without a weight ("2 eggs", written in English or Dutch) is
  weighed by the RIVM's portion sizes (Portie-online). A unit goes by the
  Dutch measures a fixed table names (`MEASURES` in
  `crates/move-core/src/tables.rs`: a piece is "stuks…", a slice "snee…"
  or "plak…", a cup "kopje" or "beker"), the plain one when the food has
  it: "stuks", 50 g for an egg, or the middle size of what is eaten, 130 g
  for a banana without its skin. The model's estimate only chooses
  between the table's weights. A plain measure more than twice the
  estimate, or less than half of it, is of something else (the whole bar
  where a square was eaten): then the measure nearest the estimate is
  taken ("stuks dubbel" for a double chicken breast), and when none is
  near, the estimate stays. Portie-online hangs several of its products
  on one food of the table; the one named as the table names the food
  speaks for it. A pack's portion weighs the pack's serving. The product shows beside the food and stays with it
  when it is logged again. "Look it up" in the form does the search for
  the owner to choose from, and taking a product off a food keeps it off.
  Only the search words are sent to Open Food Facts, under a plain app
  name; its figures were typed in from packs by that site's users and can
  be wrong. A food neither place has (a restaurant's dish, home cooking)
  is looked up on the web by Mistral, a chain's own Dutch page first; for
  a dish nobody publishes it names the parts with a usual weight each and
  the server does the sum, and turns away figures whose macros hold more
  energy than they say. Those are marked as from the web or an estimate.
  Anything else is still estimated by its kinds.
  The RIVM's two tables are not part of the program: its conditions are
  agreed by whoever downloads them, so the owner fetches them once
  (`app/server/deploy/fetch-nevo.sh` and `fetch-portie.sh`) into
  `food-tables/` beside Move's data. The server reads them at start and
  when a file changes, uses them unchanged, and the food page names them
  at its foot as the RIVM asks. Without them only packs are found and
  counts stay the model's estimate; when they arrive, the foods that had
  found nothing are looked up again.
  "Again" offers the dishes and foods logged before as a name, its amount
  and the colour of its kind, the eight newest; typing in the box
  searches all of them, and a dish is logged again whole with one tap.
- **What to have next** (on Food & drink, for today): the meal that
  comes next, what the day still asks for, and things to have for it,
  each logged with one tap. It is worked out in fixed steps
  (`crates/move-core/src/coach.rs`), the way a dietitian would go about
  it. *When*: each main meal's usual hour is the middle of the hours it
  was written down at over eight weeks (8, 12 and 18 o'clock until the
  log says otherwise), and from the clock and today's log the next thing
  is that meal, or a snack while it is still more than an hour off; on
  opening the page the form's meal is set to it. *What is left*: the day's protein, fibre and
  energy targets less what today's food gives, in grams and kilocalories
  (counted as the day's targets met at the top of the page are, so
  "about", and shown as what is still to go), a litre and a half to drink
  (Voedingscentrum), and the parts of the day's score that are short.
  *This meal's share*: what is left spread over the meals still to come,
  a snack as two fifths of a meal, with at most 50 g of protein in a meal
  and 30 g in a snack. *From your own log*: what was had at this meal
  before, scored by the protein it brings of that share, the short kinds
  it has and how often it is had, less the energy the meal has no room
  for; with few foods at a meal the owner's snacks fill in, never another
  meal's plate. Treats, alcohol, juice and what the two weeks have too
  much of are never offered. A food not had for a week is marked as a
  change; the same food at five of the last seven of a meal is a habit,
  and then the change comes first and the habit last. Drinks are offered
  while too little was drunk or when they bring protein, coffee and tea
  not from four o'clock on. No model has a part in any of that. *A
  nutritionist's read* is a Mistral model's, asked after the rest is on
  the page: told the goal, the hour, those figures, today's foods and
  what is usually had at the meal, it writes one sentence (dropped when
  it has a digit in it) and names two or three foods that are not in the
  log, to vary or to keep simple. What an idea gives is not the model's
  word: the Dutch food table is searched for it and the model picks
  which food it is, as for every logged food, and without a pick it
  counts as a standard portion of its kinds. The answer is kept until
  the day's log, the meal or what is offered changes. Without a key the
  card stands on the owner's own foods.
- **For your goal** (on Food & drink): what the owner needs to eat, and
  whether they are on track. The goal (lose fat, stay, build muscle), sex,
  year of birth and height are set in Plan & watch; the weight, the scans,
  the gym sessions and the watch come from the rest of Move. Every number
  is worked out by fixed formulas in `crates/move-core/src/nutrition.rs`,
  none by a model: resting energy by Katch-McArdle (from a scan's fat-free
  mass) or Mifflin-St Jeor, energy spent from the watch's active calories
  or an activity factor from steps and sessions, then energy to eat for the
  goal, protein per kilogram (high, medium or low, with the reason), fat,
  carbohydrates and fibre. The kinds of food are scored 0 to 10 each by the
  days a week they are eaten on, the way diet quality indexes do it (the
  PREDIMED Mediterranean screener, DASH, the `dietaryindex` R package):
  vegetables and fruit daily, whole grains, beans, nuts and fish weekly;
  red and processed meat, sweets, fried food, snacks, sugary drinks and
  alcohol kept down, the treats more strictly when losing fat. A kind
  counts on a day from a quarter of a portion. The two weeks' score (0
  to 100) is half the kinds together, a quarter the protein's share of
  the energy against its aim, and a quarter the weight's course against
  the goal's band (on course all, close half), which is how the energy is
  read; a part that cannot be judged yet is left out and the rest brought
  to 100. What the food gives is
  estimated from the portions of each kind (a standard portion's protein,
  carbohydrates, fat and fibre) and only compared as a share of the
  energy. The weight's course is a line fitted to four weeks of weighings
  against the band for the goal. General guidance, not medical advice.
- **Body**: weight and tape measurements (any kind, any unit), progress
  pictures, and the gym's body composition scans. A picture of the scan
  sheet (InBody and the like) is read by a Mistral vision model (the key
  from Settings → Keys), and the owner checks every figure
  before it is saved. Progress pictures are never sent anywhere.
- **Gym reminder**: "You have been 3 days off the gym. Do you want to go
  today?", as a push notification to every phone with notifications on
  (Settings → Notifications → Phone notifications): after the chosen number
  of days off, or on a planned gym day, once a day at the chosen hour.
- **The week on Telegram**: a newsletter of the last seven days, on the
  chosen day and hour (Settings → Notifications; off until turned on, with "Send
  it now"): how the habits are going (the week's day scores against the
  week before, the two weeks' score for the goal, the kinds of food that
  are where they should be and what is furthest off), gym against the
  plan and new bests, the kinds of food against
  the week before, alcohol against the limit, weight and measurements, the
  watch's averages, and next week's gym days. Every figure is the log's
  own. Gisel or Rafael, whoever speaks Money's daily brief, writes an
  opening and a closing on Mistral, in words without numbers (an answer
  with a digit in it is dropped, and the sections go out alone); it comes
  from that persona's Telegram bot, set up in Settings → Notifications → Daily voice
  brief. Only the newsletter's own lines are sent to Mistral.
- **Move in the daily brief**: Money's daily voice brief also says how
  the gym and food habits are going, in a sentence or two, what goes well
  first: the week's gym against the plan, yesterday's food score with
  what it had in full and what was furthest off, and the two weeks for
  the goal. The lines are Move's own (`habit_lines` in
  `crates/move-core/src/newsletter.rs`), handed to the brief as facts;
  with nothing logged in Move the brief is about money alone. The persona
  speaks to the habits, never the body or the weight.
- **Watch data**: Samsung Health has no login a server can use, so the
  phone sends the watch's data itself. Samsung Health syncs to Health
  Connect, and the HC Webhook app (Google Play,
  github.com/mcnaveen/health-connect-webhook) posts what is new to
  `POST /move/health-hook` with its own token (Settings → Connections makes
  it; see `app/server/README.md`). Kept: steps, distance, active and
  total calories, sleep with its stages (deep, REM, light, awake),
  resting pulse, heart rate variability, exercise sessions (with their
  distance and pulse when sent), weight, body fat, lean mass, resting
  energy and VO2 max. Health Connect sends an exercise's type as a
  number; the table in `crates/move-core/src/hook.rs` names them (79 is
  walking, 8 biking, 70 strength training), and sessions stored earlier
  as "Exercise (type 79)" are renamed. Records are kept one by one, so a
  delivery sent twice changes nothing, an edit or deletion on the phone
  is followed, and two apps counting the same steps give the larger
  total, not the sum. The parser follows the app's documented payload.
- **What the watch says** (Plan & watch): the last seven days against
  the three weeks before (exercise, steps, sleep, resting pulse, active
  energy, distance, heart rate variability); minutes of exercise a week
  by kind of sport over twelve weeks against the 150 minutes a week of
  the WHO's guideline; the last four weeks by kind; steps a day against
  your average; sleep a night by stage against seven hours; resting
  pulse, heart rate variability and energy spent a day. A figure the
  phone does not send is left out, not drawn as nothing.
- **One value a day, every source kept**: a day's weight or body fat can
  come by hand, from a scan and from the watch. Each source keeps its own;
  the day's value is the first of by hand, scan, watch, and Body shows the
  others beside it (and body fat as one line per source).
- **Over or under the calories**: read off the body, not the plate. The
  weight's four-week course times 7700 kcal a kilogram is what was eaten
  beyond (or short of) what was spent; Food & drink → For your goal shows
  it against the target with its margin, and the advice says by how much
  to eat less or more. It needs three weighings ten days apart; the
  watch's count.
- **How the day is going** (Food & drink): what is logged so far against
  a usual day of yours, where the day ends with what you usually still
  log after this hour (entries now keep when they were written down), and
  what to skip, add or swap in today's log. Portions, not weighed food:
  a pace, turned into kilocalories only through the weight's course. The
  week's "Skip, add or swap" goes into the Telegram newsletter, where
  Gisel or Rafael speaks to it. Under it, the day's targets met so far:
  energy, protein, carbohydrates, fat and fibre against what For your
  goal asks, as an estimate (a food with a product and a weight by its
  pack, any other as standard portions of its kinds). The nutrients of
  For your goal show the same way from the first logged day, marked as a
  first estimate until four days are logged; the kinds and the advice
  still wait for those.
- **Names in English**: a food is named in English whatever language it
  was typed in ("mandarijn" is Mandarin, "donker brood met zalm" the
  dish Dark bread with salmon), so one food is one food in the log; what
  to search a Dutch shop for stays Dutch. What was logged before is
  renamed once, 25 names a call, in the background and with "Cut them
  now"; what was typed is kept, and typing it again is that food at once.
- **The order of Food & drink**: the day and how it is going first, then
  the form, the day's list, For your goal, the day's score and the last
  two weeks. The list shows each food once a meal with all of it added
  up ("Mandarin 3×"); a food logged more than once opens into its
  entries, each with the dish it was part of, to change or remove one.
- **Today**: the day at a glance. The figures of the gym, the food and
  the body; a quick log (a food line, a workout as one would say it, a
  weighing) that saves to the same places as the pages do; how the day's
  food is going; today's workout; and the weeks against the plan. On the
  measuring day of the week (Settings → Notifications), while something is due, a
  box over the page says what to measure, once a day on that device.
- **A missed log does not throw things off**: a session the watch
  recorded (twenty minutes or more, not a walk) counts as trained without
  being logged, for the week, the reminder and the food targets; the
  targets use the middle of the week's weighings, not the last one; and
  the weight's course is the middle of the slopes between weighings
  (Theil-Sen), so one odd morning does not turn it.
- **A line is cut as it is saved**: "chicken with rice, a salad and two
  beers" becomes a food each, with its amount, dish and kinds, in the
  same save. When the model cannot be reached the line is kept whole and
  cut at the next save or with "Cut them now". Everything logged before
  amounts were kept is cut again the same way, 25 names a call: a line
  that is one food keeps the kinds it had, a line cut into several takes
  the model's.
- **Weight forecast** (Settings → AI, off until turned on): where the
  weight is in four weeks, made once a day from the daily weights. The
  fitted line and TimesFM both forecast the last two weeks from what
  came before; the model's answer is used only when it was the closer
  one, and the line answers when the model's weights are not on the
  server. It needs twenty weighings over eight weeks.
- **Measuring reminder** (Settings → Notifications, off until turned on): once a
  week on the chosen morning, a notification naming what is due: weight
  and body composition on the watch and the waist when the last is a week
  old, a body scan when the last is older than the chosen weeks.

To try Move locally on scratch data (never the real files):

```bash
(cd app/ui && trunk build) && DEV_DB=/path/to/scratch/finance.sqlite3 \
MOVE_DB=/path/to/scratch/move.sqlite3 cargo run -p this-is-giedrius-devserver -- app/ui/dist 1430
```

Then open `http://127.0.0.1:1430/#move`.

## My day

One day of the calendar at a time (`/#day`), read from Google Calendar as
Settings → Connections → Google Calendar has it.

- **The day**: all-day entries first, then the timed ones in order on this
  device's clock, the free time between them (08:00 to 22:00, half an hour
  or longer) and what is on now. An entry that is an event in Money shows
  what it has cost, and whether it is away or without a gym.
- **What I can and can't do**: one general note in your own words, for every
  day until you change it. The daily brief and email, Move's meal ideas and
  weekly overview, Learn's tutor and Claude (`calendar_note`) are told it.
  Mistral therefore reads it, as it does "About you". It is background for
  what they say: it changes no figure and no plan. To rest the gym plan,
  mark the event "no gym" in Money.
- **From your apps**: Move's gym day, food and what is due to be measured,
  Money's bills and planned payments due that day and today's spending, and
  Learn's reviews and next lesson (today only).
- **Coming up**: the seven days after, with the payments due on them.

It only reads the calendar: entries are added and changed in Google
Calendar, which each day links to.

## Claude

The server answers Claude at `/mcp` (the Model Context Protocol), so it can
be asked about all of the platform: "what did I spend on groceries each
month this year", "how has my bench press gone", "what should I have for
dinner", and told to change it: "log 350 g of chicken curry for lunch",
"move groceries into the Food group", "mark the bike bought". Setting it up, and what is out of reach:
[app/server/README.md](app/server/README.md#claude-asking-questions-about-all-of-it).

## Learn

A curriculum of about 800 hours in five stages (Foundation, Data systems,
Compute at scale, Infrastructure, Horizon), written for one reader: a data
engineer moving to ML and data infrastructure. The map (`/#learn`) shows
every course; one that is not written yet shows its plan.

- **A course** is lessons, labs, one build and a reading list. Its place
  on the map, its outcomes and its hours are in
  `crates/learn-content/src/map.rs`.
- **A lesson** is ten to fifteen minutes of short steps: a few lines of
  text, a figure to play with, a question, and again. A question holds
  the way until it is answered. Where the lesson was left is kept, so it
  opens there again.
- **A figure** is a working model of the thing it shows (a register, an
  adder, a cache), not a picture: it computes what it draws from its
  state. Some questions are answered by bringing a figure to a state.
  The figures are Rust in `learn-content`, compiled into the web app and
  tested on their own (`cargo test -p learn-content`).
- **Review**: a question comes back after 1, 3, 7, 16, 35 and 90 days, a
  step further each time its first try is right, and back to tomorrow
  after a miss (Learn → Review).
- **A lab** is done in a terminal, on the owner's own machine, with the
  files under `learn/labs/`.
- **A build** is a project written from a spec: milestones, each with the
  command that proves it, and measures the owner records on their own
  machine. Its starter and tests are under `learn/builds/<name>/`, to be
  copied out to a repository of the owner's own; a reference solution
  that shows the tests can pass is under `learn/builds/.reference/`.
  CI runs each reference against the starter's tests. Where part of a
  build could not be run on the server it was written on (the container
  runtime's tests that need root, an x86 kernel, Miri), the README of
  the build or of its reference says which part.

**The tutor** (`crates/learn-core/src/tutor`) does two things by plain
rules, with no model, and one thing with a model:

- **The route** (the map's "Your route today"): what is due first, then
  the lesson under way or the next one, with a lesson it stands on put
  before it when that one is unfinished or did not hold, then a build's
  next milestone. Which lesson stands on which, and the ideas each
  carries, are in `crates/learn-content/src/links.rs`; a lesson with no
  line there stands on the one before it.
- **Gaps**: a question missed twice or more, or a mistake made with the
  tutor. Each names the lesson step or the build's test that shows it
  and proposes outside reading or "a new lesson worth writing". The
  owner decides; nothing is generated into the course.
- **The panel** in a lesson and a build: Explain, Hint and Check. The
  lessons stay fixed and fact-checked and the tutor points back to them
  (`lookup_lesson`); what it says is live, is **not** fact-checked, and
  is marked so on every answer. Hints climb a ladder kept in code, one
  rung a request (a question back, where it is taught, a narrower hint,
  the name of the function or idea) and never reach code: an answer with
  a block of code, or more than two lines that read as code, is withheld
  where only hints are given (Hint mode, and every mode on a build), and
  a withheld hint takes no rung. A build's reference solution
  is never part of what the model is told. A check of something that is
  run starts with the owner's prediction, an explanation is asked back
  in the owner's words, and a mistake brings the lessons' own questions
  back into Review. What the model is told is built from Learn's data on
  each call; the only memory is the exchanges the panel shows.
- **Tools** that run the owner's code (tests, a compile, Miri,
  sanitizers) are one interface (`tutor::tools::Tools`) whose only
  implementation so far runs nothing and says so: they come with the
  desktop app, on the owner's laptop. Until a tool has run, an answer
  that judges code carries a line saying nothing was run.
- **The model** is behind `tutor::Model`: Mistral on the server (the key
  and the model's name are Settings'), and a place kept for Gemini. The
  tutor's own options (the mode it opens in, how far hints go) are kept
  in Learn. The model writing new review questions is an option that is
  off and has no switch yet.

Learn's data is its own file, `learn.sqlite3`, beside `finance.sqlite3`
on the server (`LEARN_DB` points it elsewhere). The lessons' text comes
from the server (`learn_…` commands in `app/server/src/learn_commands.rs`),
so Learn runs where the server does, as Move.

To try it locally on scratch data:

```bash
(cd app/ui && trunk build) && DEV_DB=/path/to/scratch/finance.sqlite3 \
LEARN_DB=/path/to/scratch/learn.sqlite3 cargo run -p this-is-giedrius-devserver -- app/ui/dist 1430
```

Then open `http://127.0.0.1:1430/#learn`.

## Calendar

The owner's Google Calendar, read into the app's own file `calendar.sqlite3`
beside the others. Only the server syncs, every five minutes, and the server
serves the sign-in's return at `GET /google/callback`. The desktop app in
local mode and the devserver have no sync: each reads the calendar file
beside its ledger (the devserver's beside its ledger copy), which holds
nothing from Google unless a synced file was copied there.

- **Money's events**: each entry of an Events calendar becomes an event in
  Money. An all-day or multi-day entry owns its days (their day-to-day
  spending is the event's); a timed or repeating one owns only the payments
  picked into it. A new event has no budget yet, which is not €0: €0 means
  it is not a money event. When an entry is deleted in Google, an event with
  nothing of the owner's in it goes; one that holds anything of his is
  flagged "Removed from the calendar", to keep in the app or drop. Settings
  lists what was read and what each entry became. Nothing is written to
  Google.

- **Days that are not like home**: tick "Away from home" or "No gym there" on
  an event (`away`, `no_gym`) and everything reads it, from its first day to
  its last. Away: the brief and the daily email do not judge you by your days
  at home, forecasts made of those days are left out, and a day without study
  breaks no streak in Learn. No gym: Move's plan rests (no reminder, no
  planned day, no count of days off, no broken streak), in Move, the brief,
  the email and the newsletter. Nothing is copied: Money's events are read
  each time (`other_days` in `crates/core/src/events.rs`, `follow_events` in
  `move-commands` and `learn-commands`), so a changed event shows at once.

- **What is read and kept**: the title, the times and the location of each
  entry; never the descriptions or the guests. The window runs from the
  first of the running month to 366 days ahead.
- **Roles**: each calendar has one. The main calendar is **Details**, the
  other calendars the owner owns are **Events**, the rest are **Not read**.
  The roles are changed in Settings.
- **Permission**: the sign-in asks Google for permission to write events
  although this part only reads, so that the owner signs in once.
- **The return**: Google sends the browser back to the app's address, and
  the session cookie is `SameSite=Strict`, so it is Cloudflare Access, not
  the token cookie, that lets Google's redirect in. The app's address in the
  panel must therefore be the one behind the Access login
  (`https://giedriusathome.com`); a tailnet-only address cannot complete the
  sign-in.
- **Privacy**: `GET /privacy` on the server is a short page about this, the
  link given to Google.

The owner's one-time steps in Google's console:

1. Create a project and enable the Google Calendar API.
2. Google Auth Platform, Get started: an app name, the owner's address as
   support and contact email, audience External, and agree to Google's API
   services user data policy.
3. Branding: home page `https://giedriusathome.com`, privacy policy
   `https://giedriusathome.com/privacy`, authorised domain
   `giedriusathome.com`. Google does not enable "Publish app" without a home
   page and a privacy policy link.
4. Audience: Publish app, In production. In Testing a sign-in ends after
   seven days. An unverified app shows a warning page once, at the sign-in.
5. Clients: a Web application client with the redirect address
   `https://giedriusathome.com/google/callback`. Google shows the client
   secret only when the client is created.
6. In the app: Settings → Keys → Google: paste the client ID and the secret,
   Save. Then Settings → Connections → Google Calendar: Connect.

## Checks

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy -p this-is-giedrius-ui --target wasm32-unknown-unknown -- -D warnings
cargo test --workspace
cargo deny check
```

## Releases and updates

Every push to `main` that passes CI is released: once CI has passed (and
deployed the Oracle server), the Release workflow builds and signs
the app as `Giedrius.app.tar.gz`, tags the commit and publishes it with `latest.json`.
It can also be started by hand: **Actions → Release → Run workflow** (or
`gh workflow run release.yml`).

The repository is public, so GitHub's macOS runners build it for free.

- The version is the latest release's patch plus one, stamped into the build
  only; `main` keeps the last hand-set version.
- For a minor or major release, raise `version` in
  `app/src-tauri/tauri.conf.json` and `[workspace.package]` in the PR; the
  workflow uses it when it is newer than the latest release.

The installed app checks at launch and every 15 minutes, installs a new
release by itself and restarts into it once its window is not in front. It
reads the releases with a fine-grained GitHub token with read-only
**Contents** access to this repository (from when the repository was
private); paste it once under **Settings → Keys → App updates** (stored in
the secret store). Updates whose signature does not match the public key in
`tauri.conf.json` are rejected.

The signing key lives in the repository secrets `TAURI_SIGNING_PRIVATE_KEY`
and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. Losing it means releases can no
longer update installed apps; a new key needs one manual reinstall.
