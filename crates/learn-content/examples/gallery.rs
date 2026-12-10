//! Every figure of every lesson on one page, to look at them without
//! playing the lessons: each as it starts, and again after its buttons
//! were pressed and its parts hit a few times.
//!
//! ```bash
//! cargo run -p learn-content --example gallery -- app/ui/dist/gallery.html /main-<hash>.css
//! ```
//!
//! The second argument is the app's built stylesheet as the page should
//! link it; served beside the app (`app/devserver`), the page then looks
//! as the lessons do.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use learn_content::kit::{Action, Control, Figure, esc};
use learn_content::{figure, map};
use learn_types::{FigureSpec, Step};

/// One drawing with what is under it in a lesson.
fn shot(out: &mut String, figure: &dyn Figure, note: &str) {
    let (width, height) = figure.size();
    let controls: Vec<String> = figure
        .controls()
        .iter()
        .map(|control| match control {
            Control::Slider { label, shown, .. } => format!("[slider] {label}: {shown}"),
            Control::Toggle { label, on, .. } => {
                format!("[toggle] {label}: {}", if *on { "on" } else { "off" })
            }
            Control::Button { label, enabled, .. } => {
                format!("[button] {label}{}", if *enabled { "" } else { " (off)" })
            }
            Control::Pick {
                label,
                options,
                chosen,
                ..
            } => format!(
                "[pick] {label}: {}",
                options
                    .iter()
                    .enumerate()
                    .map(|(i, o)| if i == *chosen {
                        format!("«{o}»")
                    } else {
                        o.clone()
                    })
                    .collect::<Vec<_>>()
                    .join(" | ")
            ),
        })
        .collect();
    let _ = write!(
        out,
        r#"<div class="shot"><p class="note">{} · {width}×{height}</p><div class="frame"><div class="lf-stage"><svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}" class="lf-svg" style="max-width:{}px">{}</svg></div></div><p class="readout">{}</p><p class="note">{}</p></div>"#,
        esc(note),
        width * 3 / 2,
        figure.draw(),
        esc(&figure.readout()),
        esc(&controls.join("   ")),
    );
}

/// Press what can be pressed, so the page also shows a figure mid-way.
fn exercise(figure: &mut dyn Figure) {
    for _ in 0..3 {
        for control in figure.controls() {
            if let Control::Button {
                id, enabled: true, ..
            } = control
                && !matches!(id, "reset" | "clear" | "play" | "run")
            {
                figure.act(&Action::Press(id.to_owned()));
            }
        }
    }
    // The first few parts of the drawing that take a press.
    let drawing = figure.draw();
    let hits: Vec<String> = drawing
        .split("data-hit=\"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .map(str::to_owned)
        .collect();
    for hit in hits.iter().step_by(2).take(3) {
        figure.act(&Action::Hit(hit.clone()));
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().unwrap_or_else(|| "gallery.html".to_owned());
    let css = args.next().unwrap_or_default();
    let mut out = String::new();
    let _ = write!(
        out,
        r#"<!doctype html><html lang="en" data-accent="learn"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Learn: every figure</title><link rel="stylesheet" href="{}"><style>body{{margin:0;padding:24px;font-family:system-ui,sans-serif}}h1{{font-size:20px}}h2{{font-size:17px;margin:32px 0 8px}}h3{{font-size:13px;margin:16px 0 6px;font-family:ui-monospace,monospace}}.pair{{display:grid;grid-template-columns:repeat(auto-fit,minmax(340px,1fr));gap:12px}}.shot{{min-width:0}}.frame{{border-radius:12px;padding:16px;background:var(--ds-card-muted)}}.note{{font-size:11px;opacity:.7;margin:4px 0;font-family:ui-monospace,monospace;white-space:pre-wrap}}.readout{{font-size:13px;text-align:center;margin:6px 0}}</style></head><body><h1>Learn: every figure</h1>"#,
        esc(&css)
    );
    let mut count = 0;
    for stage in map::stages() {
        for course in stage.courses {
            for lesson in (course.lessons)() {
                let mut seen = BTreeSet::new();
                let specs: Vec<FigureSpec> = lesson
                    .steps
                    .iter()
                    .filter_map(|step| match step {
                        Step::Figure { figure, .. } => Some(figure.clone()),
                        Step::Question(question) => question.figure.clone(),
                        _ => None,
                    })
                    .filter(|spec| seen.insert(format!("{spec:?}")))
                    .collect();
                if specs.is_empty() {
                    continue;
                }
                let _ = write!(out, "<h2>{} · {}</h2>", esc(&lesson.id), esc(&lesson.title));
                for spec in specs {
                    let params: Vec<String> = spec
                        .params
                        .iter()
                        .map(|(k, v)| format!("{k}={v}"))
                        .collect();
                    let _ = write!(out, "<h3>{} {}</h3>", esc(&spec.id), esc(&params.join(" ")));
                    let Some(mut drawn) = figure(&spec) else {
                        out.push_str("<p>MISSING</p>");
                        continue;
                    };
                    out.push_str(r#"<div class="pair">"#);
                    shot(&mut out, drawn.as_ref(), "as it starts");
                    exercise(drawn.as_mut());
                    shot(&mut out, drawn.as_ref(), "after some presses");
                    out.push_str("</div>");
                    count += 1;
                }
            }
        }
    }
    out.push_str("</body></html>");
    if let Err(why) = std::fs::write(&path, out) {
        eprintln!("could not write {path}: {why}");
        std::process::exit(1);
    }
    println!("{count} figures written to {path}");
}
