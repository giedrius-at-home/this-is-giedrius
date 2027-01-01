# The design system

One change here reaches every app. What each piece looks like is in Settings
→ Design system, drawn by `../pages/design.rs`: a piece that is added or
changed is added or changed there too, in the same change.

## The look

- A black frame with a rail of icons; the page is one rounded panel in it.
- White cards on a pale grey page; in the dark, charcoal cards on
  near-black. Light is the default, both are first-class.
- Blue and pink, **no purple**. Money is blue, Move pink, Learn cyan, My day
  teal. Greys lean to blue.
- One card in full colour on a page (`.hero`), the rest quiet.
- Pill tabs with an icon, big thin figures, few lines and few words.

## Where to change what

| To change | Edit |
|---|---|
| A colour, size, radius or shadow | `styles/design-tokens.css` **and** the same value in `design/tokens/*.json`. Nothing generates one from the other |
| An app's own colour | `[data-accent=…]` in `design-tokens.css`, and `accent.tokens.json` |
| The frame, page light, cards, `.hero`, `.metric-strip` | `styles/glass.css` |
| The side panel | `side.rs`, `styles/side.css` |
| Buttons, cards, tabs, fields, tables, `Metric`, `Popup` | `mod.rs` |
| Class strings that screens repeat | `patterns.rs` |
| The rail's buttons | `rail.rs` |
| A page's panel, folded or open; Edit layout's controls | `panel.rs`, `arrange.rs` |
| How blocks stand, move and are sized | `board.rs` |
| An icon | `icons.rs`: the variant, its paths, `ALL` and its length |
| Charts | `charts/` |

## Rules

- Colours are tokens with both themes in them (`light-dark(…)`), used by
  role: `bg-card-strong`, `text-fg-muted`. Tailwind's own colours are off,
  so `text-white` or `bg-blue-500` silently does nothing.
- Text keeps a contrast of 4.5:1 or more in both themes. On `.hero` the text
  tokens turn white by themselves.
- No meaning by colour alone: a word, sign or icon says it too.
- A card inside a card is not boxed again (`glass.css` sees to it).
- `cn([…])` joins classes, and a later one replaces an earlier one of its kind.
- Everything works from the keyboard and has a name (`aria-label`) when it is
  only an icon.
