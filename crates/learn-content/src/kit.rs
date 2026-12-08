//! What every figure is made of: the [`Figure`] trait the UI drives, the
//! controls drawn under a figure, and small SVG pieces.
//!
//! A figure is a plain state machine. The UI draws [`Figure::draw`] as the
//! inside of an `<svg>`, the controls beneath it, and sends every press,
//! slide and tick to [`Figure::act`]. Nothing here touches the browser, so
//! a figure is tested like any other Rust value.
//!
//! Looks come from the classes in `app/ui/styles/learn.css` (`lf-…`), which
//! read the design system's colours and follow the light and dark theme. A
//! figure uses these classes and no colour of its own:
//!
//! - **Text** ([`Svg::text`] adds `lf-text`, 13 units): where it sits,
//!   `lf-mid` (centred on the point) or `lf-end` (ending at it); its size,
//!   `lf-tiny` (9.5), `lf-small` (11), `lf-big` (17, semi-bold) or
//!   `lf-digit` (20, monospace, for a bit or a hex digit); `lf-mono`,
//!   `lf-bold`; its colour, `lf-muted`, `lf-good`, `lf-bad`, `lf-warn`,
//!   `lf-accent`, or `lf-on-ink` on top of an `lf-on` shape.
//! - **Shapes**: `lf-box` (a quiet box), `lf-bit` (a cell that can be
//!   pressed), `lf-on` (filled dark: on, set, chosen), `lf-soft` (a faint
//!   fill, no edge), `lf-clear` (invisible, to widen what takes a press),
//!   `lf-dot` (a small node); `lf-c1` to `lf-c6` (a tinted fill with an
//!   edge, one per kind of thing); `lf-fill-good`, `lf-fill-bad`,
//!   `lf-fill-warn`, `lf-fill-accent` (a state); `lf-chosen` and
//!   `lf-flash` (an accent edge: picked, or just changed).
//! - **Lines**: `lf-line` (plain), `lf-rule` (a hairline), `lf-wire` (a
//!   wire carrying 0) and `lf-live` (carrying 1), `lf-good-line`,
//!   `lf-bad-line`, `lf-accent-line`; `lf-thin` and `lf-dash` change any
//!   of them; `lf-none` for a path that must not be filled.
//!
//! Colour never carries meaning alone: a state is also in the text of the
//! drawing or in [`Figure::readout`].
//!
//! A drawing is at most 400 units wide (it is shown at up to one and a
//! half times that, and shrinks on a phone, where 400 units are about
//! 340 px: so no text under `lf-tiny`, and little of that).

use std::fmt::Write as _;

/// Something to press or slide under a figure.
#[derive(Clone, Debug, PartialEq)]
pub enum Control {
    Slider {
        id: &'static str,
        label: String,
        min: f64,
        max: f64,
        step: f64,
        value: f64,
        /// The value as the owner reads it ("8 bits").
        shown: String,
    },
    Toggle {
        id: &'static str,
        label: String,
        on: bool,
    },
    Button {
        id: &'static str,
        label: String,
        enabled: bool,
    },
    /// One of a few named options.
    Pick {
        id: &'static str,
        label: String,
        options: Vec<String>,
        chosen: usize,
    },
}

impl Control {
    pub fn id(&self) -> &'static str {
        match self {
            Self::Slider { id, .. }
            | Self::Toggle { id, .. }
            | Self::Button { id, .. }
            | Self::Pick { id, .. } => id,
        }
    }
}

pub fn slider(
    id: &'static str,
    label: &str,
    (min, max, step): (f64, f64, f64),
    value: f64,
    shown: impl Into<String>,
) -> Control {
    Control::Slider {
        id,
        label: label.to_owned(),
        min,
        max,
        step,
        value,
        shown: shown.into(),
    }
}

pub fn toggle(id: &'static str, label: &str, on: bool) -> Control {
    Control::Toggle {
        id,
        label: label.to_owned(),
        on,
    }
}

pub fn button(id: &'static str, label: &str, enabled: bool) -> Control {
    Control::Button {
        id,
        label: label.to_owned(),
        enabled,
    }
}

pub fn pick(id: &'static str, label: &str, options: &[&str], chosen: usize) -> Control {
    Control::Pick {
        id,
        label: label.to_owned(),
        options: options.iter().map(|o| (*o).to_owned()).collect(),
        chosen,
    }
}

/// What the owner did to a figure.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// A slider moved to a value.
    Set(String, f64),
    /// A button pressed, or a toggle flipped.
    Press(String),
    /// An option picked.
    Pick(String, usize),
    /// A part of the drawing pressed (its `data-hit`).
    Hit(String),
    /// Time passed, while [`Figure::ticking`].
    Tick,
}

impl Action {
    /// The id pressed, when this is a press of a control.
    pub fn pressed(&self) -> Option<&str> {
        match self {
            Self::Press(id) => Some(id),
            _ => None,
        }
    }

    /// The value, when this sets the slider `id`.
    pub fn set(&self, id: &str) -> Option<f64> {
        match self {
            Self::Set(to, value) if to == id => Some(*value),
            _ => None,
        }
    }

    /// The option, when this picks one of `id`.
    pub fn picked(&self, id: &str) -> Option<usize> {
        match self {
            Self::Pick(to, option) if to == id => Some(*option),
            _ => None,
        }
    }

    /// The rest of the hit's name after `prefix` ("bit:" gives "3").
    pub fn hit(&self, prefix: &str) -> Option<&str> {
        match self {
            Self::Hit(id) => id.strip_prefix(prefix),
            _ => None,
        }
    }
}

/// A figure a lesson is played on.
pub trait Figure: Send + Sync {
    /// The drawing's width and height, in its own units.
    fn size(&self) -> (u32, u32);
    /// The drawing: what goes inside the `<svg>`.
    fn draw(&self) -> String;
    /// The controls under the drawing. Their ids and kinds stay the same
    /// for a figure's life; values, labels and whether a button works may
    /// change.
    fn controls(&self) -> Vec<Control> {
        Vec::new()
    }
    fn act(&mut self, action: &Action);
    /// What the figure shows now, in a sentence: read under it, and by a
    /// screen reader in place of the drawing.
    fn readout(&self) -> String;
    /// Whether the figure is in the state `goal` names (`key=value`, more
    /// than one joined by `&`).
    fn reached(&self, _goal: &str) -> bool {
        false
    }
    /// Milliseconds between [`Action::Tick`]s while it plays by itself.
    fn ticking(&self) -> Option<u32> {
        None
    }
}

/// The `key=value` pairs of a goal.
pub fn wanted(goal: &str) -> impl Iterator<Item = (&str, &str)> {
    goal.split('&').filter_map(|pair| pair.split_once('='))
}

/// Whether every pair of `goal` holds by `holds`.
pub fn all_wanted(goal: &str, holds: impl Fn(&str, &str) -> bool) -> bool {
    let mut any = false;
    for (key, value) in wanted(goal) {
        any = true;
        if !holds(key, value) {
            return false;
        }
    }
    any
}

/// Text made safe inside SVG or HTML.
pub fn esc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

/// A drawing being put together.
#[derive(Clone, Debug, Default)]
pub struct Svg(String);

impl Svg {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn done(self) -> String {
        self.0
    }

    /// Markup as it is.
    pub fn raw(&mut self, markup: &str) -> &mut Self {
        self.0.push_str(markup);
        self
    }

    /// A box with rounded corners.
    pub fn rect(&mut self, (x, y, w, h): (f64, f64, f64, f64), r: f64, class: &str) -> &mut Self {
        let _ = write!(
            self.0,
            r#"<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}" class="{class}"/>"#
        );
        self
    }

    /// Text at a point. `class` says how it sits: `lf-mid` centres it,
    /// `lf-end` ends it there.
    pub fn text(&mut self, (x, y): (f64, f64), class: &str, text: &str) -> &mut Self {
        let _ = write!(
            self.0,
            r#"<text x="{x}" y="{y}" class="lf-text {class}">{}</text>"#,
            esc(text)
        );
        self
    }

    pub fn line(&mut self, (x1, y1): (f64, f64), (x2, y2): (f64, f64), class: &str) -> &mut Self {
        let _ = write!(
            self.0,
            r#"<line x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}" class="{class}"/>"#
        );
        self
    }

    pub fn circle(&mut self, (cx, cy): (f64, f64), r: f64, class: &str) -> &mut Self {
        let _ = write!(
            self.0,
            r#"<circle cx="{cx}" cy="{cy}" r="{r}" class="{class}"/>"#
        );
        self
    }

    pub fn path(&mut self, d: &str, class: &str) -> &mut Self {
        let _ = write!(self.0, r#"<path d="{d}" class="{class}"/>"#);
        self
    }

    /// A line from one point to another through right-angle corners
    /// (across, then down, then across): a wire in a circuit.
    pub fn wire(&mut self, (x1, y1): (f64, f64), (x2, y2): (f64, f64), class: &str) -> &mut Self {
        let mid = (x1 + x2) / 2.0;
        self.path(
            &format!("M{x1} {y1} H{mid} V{y2} H{x2}"),
            &format!("lf-none {class}"),
        )
    }

    /// A line ending in an arrow head at the second point.
    pub fn arrow(&mut self, (x1, y1): (f64, f64), (x2, y2): (f64, f64), class: &str) -> &mut Self {
        let (dx, dy) = (x2 - x1, y2 - y1);
        let len = dx.hypot(dy).max(0.001);
        let (ux, uy) = (dx / len, dy / len);
        let (bx, by) = (x2 - ux * 7.0, y2 - uy * 7.0);
        let (px, py) = (-uy * 3.5, ux * 3.5);
        self.line((x1, y1), (bx, by), class);
        let _ = write!(
            self.0,
            r#"<polygon points="{x2},{y2} {},{} {},{}" class="{class} lf-head"/>"#,
            bx + px,
            by + py,
            bx - px,
            by - py
        );
        self
    }

    /// What `inside` draws, as something to press: sends
    /// [`Action::Hit`] with `id`. `label` is read out in its place.
    pub fn hit(&mut self, id: &str, label: &str, inside: impl FnOnce(&mut Self)) -> &mut Self {
        let _ = write!(
            self.0,
            r#"<g data-hit="{}" role="button" tabindex="0" aria-label="{}" class="lf-hit">"#,
            esc(id),
            esc(label)
        );
        inside(self);
        self.0.push_str("</g>");
        self
    }

    /// What `inside` draws, moved by (`x`, `y`).
    pub fn at(&mut self, (x, y): (f64, f64), inside: impl FnOnce(&mut Self)) -> &mut Self {
        let _ = write!(self.0, r#"<g transform="translate({x} {y})">"#);
        inside(self);
        self.0.push_str("</g>");
        self
    }
}

/// `value` with thin spaces between its thousands ("16 777 216").
pub fn grouped(value: u128) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('\u{202f}');
        }
        out.push(c);
    }
    out
}

/// A count with its noun: "1 miss", "3 misses".
pub fn counted(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// A count as a size people say: "4 KiB", "1.5 GiB".
pub fn bytes(count: f64) -> String {
    const UNITS: [&str; 6] = ["B", "KiB", "MiB", "GiB", "TiB", "PiB"];
    let mut value = count;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if value.fract() == 0.0 {
        format!("{value:.0} {}", UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goals_are_pairs() {
        assert!(all_wanted("value=5&bits=8", |k, v| matches!(
            (k, v),
            ("value", "5") | ("bits", "8")
        )));
        assert!(!all_wanted("value=5&bits=8", |k, _| k == "value"));
        assert!(!all_wanted("", |_, _| true));
    }

    #[test]
    fn text_is_escaped_and_numbers_grouped() {
        assert_eq!(esc("a<b & \"c\""), "a&lt;b &amp; &quot;c&quot;");
        assert_eq!(grouped(16_777_216), "16\u{202f}777\u{202f}216");
        assert_eq!(grouped(256), "256");
        assert_eq!(bytes(4096.0), "4 KiB");
        assert_eq!(bytes(1536.0), "1.5 KiB");
        let mut svg = Svg::new();
        svg.hit("bit:3", "Bit 3", |s| {
            s.rect((0.0, 0.0, 10.0, 10.0), 2.0, "lf-box");
        });
        let out = svg.done();
        assert!(out.contains(r#"data-hit="bit:3""#) && out.ends_with("</g>"));
    }
}
