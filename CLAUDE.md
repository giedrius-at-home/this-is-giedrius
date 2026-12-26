# Working on This is Giedrius

What the app is and where things live: `README.md`.

## Screens: the design system first

Every shared piece of the UI is in `app/ui/src/ds` and is shown in Settings →
Design system (`app/ui/src/pages/design.rs`). For anything on a screen, in
this order:

1. **Reuse.** Look in `ds` (`mod.rs`, `patterns.rs`, `panel.rs`, `charts/`, …)
   for a piece that does it, and use that.
2. **Edit.** If one almost does it, change it there (a prop, a variant), so
   every screen gets the change.
3. **Add.** If there is none, make the piece in `ds` and add it to
   `pages/design.rs`, in the same change.
4. **Then use it** on the screen that needs it.

A screen does not style a button, link, field, card or icon of its own. An
icon is an `Icon` from `ds/icons.rs` (Lucide).

## Words on screen

Only words that say something: a name or an icon, no filler such as "pages"
after an app's name.

## Settings

Settings is not an app: the button in every app's header opens it. Anything
that is set up goes there under its topic (`Section` in
`app/ui/src/settings.rs`), and every key, password or token under Keys. What
an app plans with stays in the app.
