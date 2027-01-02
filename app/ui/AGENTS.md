# The screens

Leptos, compiled to WASM by Trunk, with Tailwind 4. The same build is the
website, the phone's app and the Mac app's window.

## Screens: the design system first

Every shared piece of the UI is in `src/ds` and is shown in Settings →
Design system (`src/pages/design.rs`). For anything on a screen, in this
order:

1. **Reuse.** Look in `ds` for a piece that does it, and use that.
2. **Edit.** If one almost does it, change it there (a prop, a variant), so
   every screen gets the change.
3. **Add.** If there is none, make the piece in `ds` and add it to
   `pages/design.rs`, in the same change.
4. **Then use it** on the screen that needs it.

A screen does not style a button, link, field, card or icon of its own. An
icon is an `Icon` from `ds/icons.rs` (Lucide). A new look is a change in
`ds` and `styles`, not in the screens: see `src/ds/AGENTS.md`.

## Words on screen

Only words that say something: a name or an icon, no filler such as "pages"
after an app's name.

## Settings

Settings is not an app: the button at the foot of the rail opens it (on a
phone, the one in the app's header). Anything that is set up goes there under
its topic (`Section` in `src/settings.rs`), and every key, password or token
under Keys. What an app plans with stays in the app.

## Where things are

| Path | What |
|---|---|
| `src/main.rs` | The home screen, Money's shell, which app is on screen (`Which`) |
| `src/shell.rs` | The frame every app is drawn in: `AppFrame`, the header, `AppTabs` |
| `src/sidebar.rs` | The black rail, and the bar at the bottom of a phone |
| `src/split.rs`, `strip.rs`, `pairs.rs` | A second page beside the first, the page tabs on top, saved pairs |
| `src/settings.rs`, `src/pages/manage` | Settings: its sections, and the panels in them |
| `src/pages` | Money's pages, one module each |
| `src/day`, `src/moves`, `src/learn` | My day, Move, Learn |
| `src/opening` | The film the app opens with: `story.rs` what it shows, `reel.rs` when, `scene.rs` and `shaders` how it is drawn (WebGL 2, all from Rust). Its colours and letters (Alegreya Sans) are its own |
| `src/layout` | Pages the owner arranges: panels, tabs, Edit layout |
| `src/plots` | Plots the owner saved |
| `src/api.rs` | Calls to the backend, in the Mac app and in a browser |
| `src/browser.rs` | What is kept on the device: the look (light or dark), the address |
| `src/drafts.rs` | What is typed outlives a reload |
| `src/format.rs`, `dates.rs` | Money, numbers and days as text: use these, do not format by hand |

- **Pages the owner arranges** show their panels as blocks on a board: Money's
  Overview and Move's Today always, any other page once it was arranged. Where
  each block stands is saved twice, for a computer and for a phone (`Place`
  in `crates/types/src/ui.rs`). A panel must look right from a quarter of the
  page's width to all of it.
- **A new panel** on a page that is arranged is one `panel(…)` line in that
  page's list (`PANELS` in `pages/manage/settings.rs` is an example). Its id
  is saved in the owner's layout: never rename one.
- **Editing** opens in the `SidePanel` beside the page. `Popup` is for what
  only shows something.

## Look at it

```bash
(cd app/ui && trunk build)
DEV_DB=/scratch/finance.sqlite3 MOVE_DB=/scratch/move.sqlite3 \
LEARN_DB=/scratch/learn.sqlite3 CALENDAR_DB=/scratch/calendar.sqlite3 \
  cargo run -p this-is-giedrius-devserver -- app/ui/dist 1430
```

Open `http://127.0.0.1:1430/#money` (`#day`, `#move`, `#learn`, `#settings`).
Look at every screen a change touches in light, in dark (Settings → App →
Look) and at a phone's width (390 px).
