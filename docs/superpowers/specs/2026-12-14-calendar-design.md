# Calendar: one backend for every app, kept in step with Google Calendar

Date: 2026-12-14
Status: draft, waiting for the owner's approval.

## Intent

Owner: "can you make a shared calendar there or ability to sync from google
calendar. i always use it and want to still sync to it but i want all the
activities I do be reflected also with the events. like the gym session I
skipped was because I was somewhere. Or i did not fullfill the food intake
because of some location or overspend … if the wish is in the google
calendar already, it will go to the events." And: "tiny events like outing
with someone, can be also reflected in the events and the spenditure".
And: "make it a general one backend for all. if it is in the calendar, it
is most likely a money event but I may rework the calendar, so the app
should be reactive to changes but some general are not money events, so
they will have the budget of 0 euros."

Why: the owner plans his life in Google Calendar and will keep doing so.
The app judges his money, gym and food without knowing what was going on:
events exist only in Money and are typed in by hand; Move counts three
weeks in Lithuania as "0 of 3 planned sessions". The calendar already says
where he was and with whom, so the app should read it, and what he plans
in the app should land in the calendar.

## What exists today

- An event is a stored wish with `EventDetails` (`crates/types/src/gateway.rs`):
  dates, picked and excluded transactions, a note. It owns all day-to-day
  spending inside its dates (`crates/core/src/events.rs`, `claims`).
  Design: `2026-11-20-events-design.md`.
- Move has planned gym weekdays (`Settings::gym_days`), a reminder, a day's
  score and a newsletter; none of them know of events.
- The daily brief, the spending email, the Move newsletter and the meal
  advice get a summed-up state of Money and Move and the recent events
  (`BriefEvent`).
- There is no Google connection. The server (`app/server`) runs background
  loops (`schedule` in `main.rs`) and keeps secrets as owner-only files
  (`crates/secrets`).
- The owner's Google account has three calendars: **Activities** (what he
  plans: "In Lithuania" 22 Dec to 10 Jan all day, "Oscar" in Munich all
  day, "Luca's Birthday Dinner" 20:00 to 23:00, "Haircut", a train leg, a
  repeating all-day "Fried Chicken"), **Core** (flights, trains and
  reservations Gmail adds), and Dutch holidays.

## Decided with the owner

1. **One calendar backend for every app**, not a feature of Money.
2. **Everything in the calendar becomes an event** in the app on its own.
   Nothing is promoted by hand.
3. **Approach A, by length** (below): an all-day or multi-day entry owns
   the day-to-day spending of its days; a timed entry of a few hours owns
   nothing by its dates and takes only the payments picked into it.
4. **A budget of €0 means "not a money event"**: it stays in the calendar
   and for Move, and takes no spending.
5. **The app follows changes** made in Google Calendar: renames, moved
   dates, deletions.
6. The owner keeps using Google Calendar, and events made in the app are
   written to it.

## Goals

### The backend

- Two new crates on Move's pattern: `calendar-types` and `calendar-core`,
  with its own SQLite file `calendar.sqlite3` next to the others, and the
  commands beside them. It knows nothing about money or the gym.
- It stores **entries**: an id of its own, the Google calendar and event
  ids when it has them, title, start and end, all-day or timed, location,
  whether it repeats, where it came from (Google or the app), whether it
  was removed, and **plain**: a flag an app sets to say "this is a note in
  the calendar, not something that changes the day". Money sets it on a
  €0 event and clears it otherwise; the backend does not know why.
- Every event has an entry, also one made by hand in Money: Money's
  writes create and update it (from pull request 2 on), whether or not
  Google is connected. So Move reads only the backend, never the ledger.
- It answers: the entries in a range of days; the entries on one day; what
  changed since a given point. Money and Move read those; neither reads
  Google.

### Google Calendar

- Settings → General gets **Google Calendar**: Connect (Google's sign-in
  in the browser), the account's calendars with a role each, the time of
  the last sync and its error if it failed, Disconnect.
- Each calendar has one role: **Events** (its entries become events),
  **Details** (its entries are attached to the event whose days they fall
  in, and are context otherwise), or **Not read**. Proposed start:
  Activities = Events, Core = Details, holidays = Not read.
- The server asks Google for changes every five minutes and on "Sync now".
  Google cannot call the server, which is on the tailnet only.
- The Google client id and secret and the refresh token live in the secret
  store.
- Stored per entry: title, times, location. The description and the guest
  list are not stored.

### Money: entries become events

- After each sync a reconcile step makes the events match the entries of
  the Events calendars. It can run any number of times with the same
  result. An event made this way is a wish with `EventDetails` that also
  carries the entry's id.
- **Unpriced.** A new event has no amount yet. It is not a €0 event: an
  all-day one owns its days at once, shows `Spent` and `Usual those days`,
  gets no verdict and asks the wish ladder for nothing. Its chip reads
  `No budget yet`.
- **€0.** An event whose amount the owner sets to 0 owns no spending, by
  date or by hand, and shows as a plain row. This holds for hand-made
  events too.
- **All-day or 24 hours and longer:** owns the days it covers, exactly as
  an event does today.
- **Timed, shorter than 24 hours:** owns nothing by date. Its spending
  stays in its groups. "Add a payment" picks payments into it; a picked
  payment leaves its group as it does today. With an amount it is judged
  like any event with no days of its own (the whole amount is extra).
- **Inside another event.** A timed entry that falls inside an all-day
  event is not an event of its own: it is listed under that event as a
  detail ("Flight to Kaunas, 22 Dec 18:15"). The same goes for every entry
  of a Details calendar.
- **Repeating entries** ("Fried Chicken") become one event per occurrence
  that own nothing by date, whatever their length, so a weekly entry never
  bends the usual month. Only occurrences that start within eight weeks
  from today become events; the window moves with the days.
- **Changes in Google.** A rename or new dates change the event. A change
  from all-day to timed, or back, changes what it owns. A deleted entry
  removes its event when the event holds nothing of the owner's (no
  amount, no parts, no picked payments, no saved money, no note);
  otherwise the event stays, loses its link and shows `Removed from the
  calendar` with Keep and Drop. A kept event stays in the app only: it is
  never written to Google again.
- **Dropping in the app** an event that came from Google leaves the Google
  entry alone and remembers it, so the next sync does not bring it back.
- **Wishes.** When a new event's name equals a planned one-off wish's
  name, ignoring case, the event row offers `Same as the wish <name>`.
  Confirming gives the wish the event details and the entry's id
  (the existing "Plan as event" write) and removes the empty event.
  Nothing is merged without the owner confirming.
- **What is read at connect.** Entries that end on or after the first day
  of the running month. Earlier ones are not turned into events, so no
  past month's groups change. (Designer's call.)
- **Events the app already has.** At connect, an existing event and an
  entry with the same first and last day are offered as `Same event?`;
  confirming links them. Of the rest, those that end today or later are
  written to Google (below); past, dropped and closed ones are not.

### Move: days that explain themselves

- A day covered by an all-day entry that is not repeating and not plain
  is an **event day**. (A €0 all-day event, such as a birthday reminder,
  is plain and is not.)
- A planned gym day that is an event day is not counted as planned: the
  week reads "1 of 1 planned sessions" and names the event ("2 gym days
  fell in In Lithuania"). With no fixed gym days, the week's target is
  scaled by the days outside events, rounded up.
- No gym reminder goes out on an event day.
- Food: the targets and the day's score do not change. The day carries the
  event's name and location wherever the day is shown and wherever it is
  told to a model.
- Timed entries of today reach the meal advice ("Luca's Birthday Dinner at
  20:00, Westerkade 27"), so "what to have next" can count on a dinner
  out.

### Feedback

- The state every model gets has a **Calendar** topic: today's entries and
  the event days of the last week and the coming one, with location. The
  existing rule holds: events are explained, never roasted.

### Back to Google

- An event made in the app is written to the Events calendar chosen for
  writing (Activities) as an all-day entry over its dates.
- A change to an event's name or dates in the app is written to Google at
  once, also for an event that came from Google (in pull request 2 those
  two fields cannot be edited in the app for a Google-made event; pull
  request 4 opens them). When both sides changed between two syncs,
  Google's version wins. For a repeating entry only that occurrence is
  changed.
- Dropping an event the app made deletes its Google entry. An entry that
  came from Google is never deleted by the app.
- Amounts, verdicts and notes are not written to Google.

### Learn

- Nothing changes in Learn now. The backend is open to it.

## Non-goals

- Editing the calendar on a screen of the app: Google Calendar stays the
  place for that. (A screen to look at it was a non-goal too, until the
  owner asked for one on 2026-12-25: the My day app.)
- Other calendar providers.
- Reading descriptions, guests or attachments.
- Changing food targets on event days.
- Sync from the Mac app in local mode; only the server syncs.
- Turning past months' entries into events.

## Anti-goals

- A calendar entry must never move spending out of the groups unless it is
  an all-day, non-repeating event with a budget other than €0, or the
  owner picked the payment in.
- Nothing the owner typed on an event (amount, parts, payments, saved
  money, note) is lost because the Google entry changed or was deleted.
- The app never deletes or rewrites an entry the owner made in Google,
  apart from its own writes of name and dates when the owner edits that
  event in the app.
- No duplicate events for one calendar entry, however often the sync runs.

## Constraints

- Rust workspace; every command needs the server, the Tauri app, the
  devserver and a Tauri permission file.
- `reqwest` blocking with rustls, as the other clients use.
- The event's link to its entry and its unpriced state are optional fields
  of `EventDetails`, absent on every stored event, so `finance.sqlite3`
  needs no migration.
- Google sign-in needs a Google Cloud project of the owner's with the
  Calendar API on. Its consent screen must be set to "In production":
  in "Testing" Google ends the refresh token after seven days. The owner
  does this once; the README gets the steps.
- Every merge to main ships a release, so the work is four pull requests,
  each complete on its own:
  1. the backend, the Google connection, reading, and Settings;
  2. Money: entries become events, and follow changes;
  3. Move and the feedback;
  4. writing back to Google.
- Tests cover the reconcile rules, what an event owns, the Move week and
  the sync against recorded Google answers; not wording.

## Approaches

How a calendar entry touches spending when it arrives without an amount:

- **A. By length** (chosen by the owner). All-day and multi-day entries
  own their days; timed ones own only what is picked in. A trip is
  explained without typing anything, and a haircut cannot bend the
  groups.
- **B. Every entry owns its whole day.** One rule, but an evening entry
  would pull that day's groceries out of Groceries.
- **C. Nothing touches spending until an amount is given.** Safest for the
  budget, but an unpriced trip reads as overspending, which is what the
  owner wants to stop.

Where the calendar lives:

- **Its own backend that Money and Move read** (chosen; the owner asked
  for "a general one backend for all").
- Inside Money's wishes: Move would have to read the ledger's database to
  know about a trip. Dropped.

How Google is read:

- **Google's API with a sign-in** (chosen): it can write back, and it
  reports changes and deletions.
- The calendar's secret iCal address: no sign-in, but read-only and slow
  to show changes. Dropped because the owner wants app events in Google.

## Calls made by the designer (not asked of the owner)

- "Unpriced" and "€0" are two states, so a new trip is explained before
  the owner has typed an amount.
- 24 hours is the line between a timed entry and one that owns days.
- Repeating entries never own days.
- Timed entries inside an all-day event, and everything from a Details
  calendar, are details of that event and not events.
- Core is a Details calendar and holidays are not read, to start with.
- Only entries ending in the running month or later are read at connect.
- An event day in Move is any day of an all-day event that is not €0; the
  app does not try to tell "away" from "busy at home" by the location.
- Food targets stay as they are on event days.
- A Google deletion removes only an event the owner has typed nothing on.
- Wishes are matched by equal names only, and always confirmed.
- Polling every five minutes.
- After the builder's review: the plain flag, an entry for every event,
  the eight weeks for repeating entries, Google winning a double change,
  a kept event staying out of Google, and only current and coming events
  being written at connect.

## Left to the builder

- Module layout, command names, the table layout of `calendar.sqlite3`.
- How Google's incremental sync is used (its sync tokens, how repeating
  entries are expanded, what a full re-read does), checked against
  Google's current documentation.
- The address Google's sign-in returns to, and how the sign-in is started
  from the Mac app and from the phone's browser.
- How the reconcile step is triggered after a sync and guarded against
  running twice at once.
- How the detail lines and the new chips look, following the Events rows.
- Where the Move week's wording changes, following `newsletter.rs`.
