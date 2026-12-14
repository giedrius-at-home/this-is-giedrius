//! The daily email's HTML: the persona's layout drawn block by block in
//! the app's own look (its colours in the dark or the light theme, its
//! cards, eyebrows and budget bars), with inline styles and tables so mail
//! clients show it as meant. A chart over time is a picture attached to
//! the email (`cid:`), drawn by the sender like the same chart in the app,
//! axis, labels and legend included. A rows chart is the app's budget bar
//! in table cells. Nothing loads from the network.

use this_is_giedrius_types::notify::{
    CalloutTone, ChartKind, ChartLine, EmailBlock, EmailChart, EmailLayout, EmailStat, Palette, hex,
};

use super::html::escape;

/// Where the button leads: the apps' own address.
pub const APP_LINK: &str = "https://giedriusathome.com/";
/// The widest a plot picture is shown; it is drawn at twice that.
pub const CHART_WIDTH: u32 = 520;
/// The height a plot picture is shown at, and what is free above its top
/// grid line and under its bottom one: the axis figures beside the picture
/// are placed by these, so the sender draws by them too.
pub const PLOT_HEIGHT: u32 = 216;
pub const PLOT_EDGE: u32 = 8;
/// The app's typeface where the reader has it, then the system's.
const FONT: &str = "'Manrope Variable',Manrope,-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,Helvetica,Arial,sans-serif";

/// The palette's colours as CSS writes them.
struct Css {
    page: String,
    card: String,
    card_strong: String,
    soft: String,
    contrast: String,
    fg: String,
    muted: String,
    on_contrast: String,
    border: String,
    positive: String,
    over: String,
    accent: String,
}

impl Css {
    fn of(p: &Palette) -> Self {
        Self {
            page: hex(p.page),
            card: hex(p.card),
            card_strong: hex(p.card_strong),
            soft: hex(p.soft),
            contrast: hex(p.contrast),
            fg: hex(p.fg),
            muted: hex(p.fg_muted),
            on_contrast: hex(p.fg_on_contrast),
            border: hex(p.border),
            positive: hex(p.positive),
            over: hex(p.over),
            accent: hex(p.chart[0]),
        }
    }
}

fn row(padding: &str, inner: &str) -> String {
    format!("<tr><td style=\"padding:{padding}\">{inner}</td></tr>")
}

fn eyebrow(c: &Css, text: &str) -> String {
    format!(
        "<div style=\"font-size:11px;letter-spacing:1.4px;font-weight:600;color:{};text-transform:uppercase\">{}</div>",
        c.muted,
        escape(text)
    )
}

fn heading(c: &Css, text: &str, kicker: &str, first: bool) -> String {
    let rule = if first {
        String::new()
    } else {
        format!("border-top:1px solid {};", c.border)
    };
    let kicker = if kicker.is_empty() {
        String::new()
    } else {
        eyebrow(c, kicker)
    };
    format!(
        "<tr><td style=\"padding:12px 28px 0\"><div style=\"{rule}padding:26px 0 2px\">{kicker}\
         <h2 style=\"font-size:22px;line-height:1.25;font-weight:700;letter-spacing:-0.3px;margin:8px 0 0;color:{}\">{}</h2></div></td></tr>",
        c.fg,
        escape(text)
    )
}

fn stats(c: &Css, items: &[EmailStat]) -> String {
    let per_row = if items.len() == 4 {
        2
    } else {
        items.len().max(1)
    };
    let width = 100 / per_row;
    let rows: String = items
        .chunks(per_row)
        .map(|chunk| {
            let cells: String = chunk
                .iter()
                .map(|s| {
                    format!(
                        "<td width=\"{width}%\" valign=\"top\" style=\"padding:14px 16px;\
                         background:{};border:1px solid {};border-radius:12px\">\
                         <div style=\"font-size:12px;color:{}\">{}</div>\
                         <div style=\"font-size:24px;line-height:1.3;font-weight:700;letter-spacing:-0.4px;margin-top:4px;color:{}\">{}</div></td>",
                        c.card_strong,
                        c.border,
                        c.muted,
                        escape(&s.label),
                        c.fg,
                        escape(&s.value)
                    )
                })
                .collect();
            format!("<tr>{cells}</tr>")
        })
        .collect();
    row(
        "10px 22px",
        &format!(
            "<table role=\"presentation\" width=\"100%\" cellspacing=\"6\" cellpadding=\"0\">{rows}</table>"
        ),
    )
}

fn list(c: &Css, items: &[String]) -> String {
    let rows: String = items
        .iter()
        .map(|i| {
            format!(
                "<tr><td width=\"18\" valign=\"top\" style=\"padding:7px 0;color:{}\">•</td>\
                 <td style=\"padding:7px 0;border-bottom:1px solid {}\">{}</td></tr>",
                c.muted,
                c.border,
                escape(i)
            )
        })
        .collect();
    row(
        "6px 28px",
        &format!(
            "<table role=\"presentation\" width=\"100%\" cellspacing=\"0\" cellpadding=\"0\" \
             style=\"font-size:14px;line-height:1.55;color:{}\">{rows}</table>",
            c.fg
        ),
    )
}

fn callout(c: &Css, text: &str, tone: CalloutTone) -> String {
    let color = match tone {
        CalloutTone::Plain => &c.accent,
        CalloutTone::Good => &c.positive,
        CalloutTone::Warn => &c.over,
    };
    row(
        "10px 28px",
        &format!(
            "<div style=\"padding:14px 16px;background:{};border-left:4px solid {color};\
             border-radius:8px;font-size:15px;line-height:1.6;font-weight:600;color:{}\">{}</div>",
            c.soft,
            c.fg,
            escape(text)
        ),
    )
}

/// The app's budget bar, one a row: the name and "spent of limit", the bar
/// (over its limit in the over colour), and what is left.
fn rows(c: &Css, chart: &EmailChart) -> String {
    let value = |series: usize, i: usize| {
        chart
            .series
            .get(series)
            .and_then(|s| s.values.get(i).copied().flatten())
            .unwrap_or(0.0)
            .max(0.0)
    };
    chart
        .labels
        .iter()
        .enumerate()
        .map(|(i, label)| {
            let (done, limit) = (value(0, i), value(1, i));
            let over = done > limit;
            let scale = done.max(limit).max(f64::MIN_POSITIVE);
            let filled = ((done / scale * 100.0).round() as i64).clamp(0, 100);
            let cell = |width: i64, color: &str| {
                if width > 0 {
                    format!(
                        "<td width=\"{width}%\" height=\"10\" style=\"background:{color};border-radius:999px;font-size:0;line-height:0\">&nbsp;</td>"
                    )
                } else {
                    String::new()
                }
            };
            let rest = if chart.series.len() < 2 {
                String::new()
            } else if over {
                format!(
                    "Over limit <span style=\"font-weight:600;color:{}\">{}</span>",
                    c.over,
                    escape(&chart.print(done - limit))
                )
            } else {
                format!(
                    "Left <span style=\"font-weight:600;color:{}\">{}</span>",
                    c.fg,
                    escape(&chart.print(limit - done))
                )
            };
            format!(
                "<tr><td style=\"padding:12px 0 6px;font-size:14px;font-weight:600;color:{fg}\">{}</td>\
                 <td align=\"right\" style=\"padding:12px 0 6px;font-size:14px;color:{muted}\">{}</td></tr>\
                 <tr><td colspan=\"2\"><table role=\"presentation\" width=\"100%\" cellspacing=\"0\" \
                 cellpadding=\"0\" style=\"background:{soft};border-radius:999px\"><tr>{}{}</tr></table></td></tr>\
                 <tr><td colspan=\"2\" style=\"padding:6px 0 0;font-size:12px;color:{muted}\">{rest}</td></tr>",
                escape(label),
                escape(chart.notes.get(i).map_or("", String::as_str)),
                cell(filled, if over { &c.over } else { &c.accent }),
                cell(100 - filled, &c.soft),
                fg = c.fg,
                muted = c.muted,
                soft = c.soft,
            )
        })
        .collect()
}

/// The printed labels under a chart as table cells, each centred under
/// its point or bar: `(width in thousandths, text, alignment)`.
fn axis_cells(chart: &EmailChart) -> Vec<(u32, String, &'static str)> {
    let n = chart.labels.len();
    let step = chart.label_step().max(1);
    let mut cells = Vec::new();
    if n == 0 {
        return cells;
    }
    if chart.kind == ChartKind::Bars {
        // Bands of equal width; a label sits in the middle of its group.
        let lead = (step - 1) / 2;
        let mut at = 0;
        while at < n {
            let size = step.min(n - at);
            let text = chart.labels.get(at + lead).filter(|_| size == step);
            cells.push((
                (size * 1000 / n) as u32,
                text.cloned().unwrap_or_default(),
                "center",
            ));
            at += size;
        }
        return cells;
    }
    // Points from edge to edge: the first label starts at the left edge,
    // the others are centred on their points.
    let spans = (n - 1).max(1) * 2;
    let mut used = 0;
    let mut at = 0;
    while at < n {
        let (size, align) = if at == 0 {
            (step, "left")
        } else if at == n - 1 {
            (step, "right")
        } else {
            (step * 2, "center")
        };
        let size = size.min(spans - used);
        if size == 0 {
            break;
        }
        let whole = at == 0 || at == n - 1 || size == step * 2;
        cells.push((
            (size * 1000 / spans) as u32,
            if whole {
                chart.labels[at].clone()
            } else {
                String::new()
            },
            align,
        ));
        used += size;
        at += step;
    }
    if used < spans {
        cells.push((
            ((spans - used) * 1000 / spans) as u32,
            String::new(),
            "left",
        ));
    }
    cells
}

/// The app's legend: a small square in each series' colour (a dashed rule
/// for a dashed line) and its name, centred under the chart.
fn legend(c: &Css, chart: &EmailChart, palette: &Palette) -> String {
    let all: Vec<_> = chart.series.iter().chain(&chart.lines).collect();
    if all.len() < 2 && chart.marker.is_none() {
        return String::new();
    }
    let mut items: Vec<String> = all
        .iter()
        .map(|s| {
            let color = hex(s.color.rgb(palette));
            let mark = if s.line == ChartLine::Dashed {
                format!(
                    "<span style=\"display:inline-block;width:12px;height:0;border-top:2px dashed {color};vertical-align:middle\"></span>"
                )
            } else {
                format!(
                    "<span style=\"display:inline-block;width:8px;height:8px;border-radius:2px;background:{color};vertical-align:middle\"></span>"
                )
            };
            format!(
                "<span style=\"display:inline-block;white-space:nowrap;margin:0 8px\">{mark}&nbsp;{}</span>",
                escape(&s.name)
            )
        })
        .collect();
    if let Some((_, name)) = &chart.marker {
        items.push(format!(
            "<span style=\"display:inline-block;white-space:nowrap;margin:0 8px\">\
             <span style=\"display:inline-block;width:0;height:10px;border-left:2px dashed {};vertical-align:middle\"></span>&nbsp;{}</span>",
            c.muted,
            escape(name)
        ));
    }
    format!(
        "<div style=\"text-align:center;font-size:12px;line-height:22px;color:{};margin-top:8px\">{}</div>",
        c.muted,
        items.join(" ")
    )
}

/// A chart over time as the app lays it out: the axis figures on the left,
/// each centred on its grid line, the plot picture, the labels under it
/// and the legend.
fn plot(c: &Css, chart: &EmailChart, palette: &Palette) -> String {
    let (_, _, ticks) = chart.axis();
    let texts: Vec<String> = ticks.iter().rev().map(|t| chart.print(*t)).collect();
    let longest = texts.iter().map(|t| t.chars().count()).max().unwrap_or(1);
    let axis = (longest * 7 + 10).max(28);
    let gap = (PLOT_HEIGHT - 2 * PLOT_EDGE) / 4;
    let figures: String = texts
        .iter()
        .enumerate()
        .map(|(i, text)| {
            let height = if i + 1 == texts.len() { 2 * PLOT_EDGE } else { gap };
            format!(
                "<tr><td height=\"{height}\" valign=\"top\" align=\"right\" style=\"height:{height}px;\
                 padding:0 8px 0 0;font-size:11px;line-height:{}px;white-space:nowrap;color:{}\">{}</td></tr>",
                2 * PLOT_EDGE,
                hex(palette.chart_axis),
                escape(text)
            )
        })
        .collect();
    let labels: String = axis_cells(chart)
        .iter()
        .map(|(width, text, align)| {
            format!(
                "<td width=\"{}.{}%\" align=\"{align}\" style=\"font-size:11px;line-height:16px;\
                 white-space:nowrap;overflow:visible;padding:4px 0 0;color:{}\">{}</td>",
                width / 10,
                width % 10,
                hex(palette.chart_axis),
                escape(text)
            )
        })
        .collect();
    format!(
        "<table role=\"presentation\" width=\"100%\" cellspacing=\"0\" cellpadding=\"0\" style=\"margin-top:12px\">\
         <tr><td width=\"{axis}\" valign=\"top\" style=\"width:{axis}px\">\
         <table role=\"presentation\" width=\"100%\" cellspacing=\"0\" cellpadding=\"0\">{figures}</table></td>\
         <td valign=\"top\"><img src=\"cid:{cid}\" width=\"{CHART_WIDTH}\" height=\"{PLOT_HEIGHT}\" alt=\"{alt}\" \
         style=\"display:block;width:100%;height:{PLOT_HEIGHT}px;border:0\"></td></tr>\
         <tr><td></td><td><table role=\"presentation\" width=\"100%\" cellspacing=\"0\" cellpadding=\"0\" \
         style=\"table-layout:fixed\"><tr>{labels}</tr></table></td></tr></table>{legend}",
        cid = escape(&chart.cid()),
        alt = escape(&chart.title),
        legend = legend(c, chart, palette),
    )
}

/// A chart in the app's card: its title and description, then the chart.
fn chart(c: &Css, chart: &EmailChart, palette: &Palette) -> String {
    let description = if chart.description.is_empty() {
        String::new()
    } else {
        format!(
            "<div style=\"font-size:13px;line-height:1.5;color:{};margin-top:3px\">{}</div>",
            c.muted,
            escape(&chart.description)
        )
    };
    let title = format!(
        "<div style=\"font-size:16px;font-weight:700;letter-spacing:-0.2px;color:{}\">{}</div>{description}",
        c.fg,
        escape(&chart.title)
    );
    let body = if chart.kind == ChartKind::Rows {
        format!(
            "{title}<table role=\"presentation\" width=\"100%\" cellspacing=\"0\" cellpadding=\"0\" style=\"margin-top:4px\">{}</table>",
            rows(c, chart)
        )
    } else {
        format!("{title}{}", plot(c, chart, palette))
    };
    row(
        "12px 22px",
        &format!(
            "<div style=\"padding:18px 16px 14px;border:1px solid {};border-radius:14px;background:{}\">{body}</div>",
            c.border, c.card_strong
        ),
    )
}

fn block(
    c: &Css,
    block: &EmailBlock,
    charts: &[EmailChart],
    first: bool,
    palette: &Palette,
) -> String {
    match block {
        EmailBlock::Heading { text, kicker } => heading(c, text, kicker, first),
        EmailBlock::Text { text } => row(
            "8px 28px",
            &format!(
                "<p style=\"font-size:15px;line-height:1.7;margin:0;color:{}\">{}</p>",
                c.fg,
                escape(text)
            ),
        ),
        EmailBlock::Stats { items } => stats(c, items),
        EmailBlock::List { items } => list(c, items),
        EmailBlock::Callout { text, tone } => callout(c, text, *tone),
        EmailBlock::Quote { text } => row(
            "14px 28px",
            &format!(
                "<div style=\"font-size:22px;line-height:1.35;font-weight:700;letter-spacing:-0.3px;color:{}\">“{}”</div>",
                c.fg,
                escape(text)
            ),
        ),
        EmailBlock::Chart { id } => charts
            .iter()
            .find(|chart| &chart.id == id)
            .map(|found| chart(c, found, palette))
            .unwrap_or_default(),
        EmailBlock::Divider => row(
            "12px 28px",
            &format!(
                "<div style=\"border-top:1px solid {};font-size:0;line-height:0\">&nbsp;</div>",
                c.border
            ),
        ),
    }
}

/// The whole email: the persona's headline, the blocks, and the foot.
/// `date` is the day in words; `sample` marks a test; `palette` is the
/// app's dark or light look.
pub fn render(
    layout: &EmailLayout,
    charts: &[EmailChart],
    name: &str,
    date: &str,
    sample: bool,
    palette: &Palette,
) -> String {
    let c = Css::of(palette);
    let blocks: String = layout
        .blocks
        .iter()
        .enumerate()
        .map(|(i, b)| block(&c, b, charts, i == 0, palette))
        .collect();
    let edition = if sample {
        format!("Test · {date}")
    } else {
        date.to_owned()
    };
    let tagline = if layout.tagline.is_empty() {
        String::new()
    } else {
        format!(
            "<p style=\"font-size:17px;line-height:1.5;margin:0;color:{}\">{}</p>",
            c.muted,
            escape(&layout.tagline)
        )
    };
    let scheme = if palette == &Palette::DARK {
        "dark"
    } else {
        "light"
    };
    format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" \
         content=\"width=device-width,initial-scale=1\"><meta name=\"color-scheme\" content=\"{scheme}\">\
         <meta name=\"supported-color-schemes\" content=\"{scheme}\"><title>{title}</title></head>\
         <body style=\"margin:0;background:{page};color:{fg};font-family:{FONT}\">\
         <div style=\"display:none;max-height:0;overflow:hidden\">{preview}</div>\
         <table role=\"presentation\" width=\"100%\" cellspacing=\"0\" cellpadding=\"0\" bgcolor=\"{page}\" style=\"background:{page}\"><tr><td align=\"center\" style=\"padding:24px 8px\">\
         <table role=\"presentation\" width=\"100%\" cellspacing=\"0\" cellpadding=\"0\" bgcolor=\"{card}\" style=\"max-width:640px;background:{card};border:1px solid {border};border-radius:20px;overflow:hidden;font-family:{FONT}\">\
         <tr><td style=\"padding:20px 28px;border-bottom:1px solid {border};color:{muted};font-size:11px;letter-spacing:1.4px;font-weight:600\">GIEDRIUS / DAILY <span style=\"float:right\">{upper}</span></td></tr>\
         <tr><td style=\"padding:30px 28px 8px\">{edition}\
         <h1 style=\"font-size:36px;line-height:1.1;font-weight:800;letter-spacing:-1.1px;margin:12px 0 12px;color:{fg}\">{headline}</h1>{tagline}</td></tr>\
         <tr><td style=\"font-size:0;line-height:0;height:10px\">&nbsp;</td></tr>{blocks}\
         <tr><td style=\"padding:22px 28px 28px\">\
         <a href=\"{APP_LINK}\" style=\"display:inline-block;padding:13px 22px;background:{contrast};color:{on_contrast};text-decoration:none;border-radius:999px;font-weight:700;font-size:14px\">Open the apps ↗</a>\
         <p style=\"font-size:14px;margin:22px 0 0;color:{fg}\"><b>— {name}</b></p></td></tr>\
         <tr><td style=\"padding:18px 28px;border-top:1px solid {border};font-size:11px;color:{muted};line-height:1.6\">\
         {name} chose what to show and wrote the words; every chart is drawn by the app from your own records. \
         Forecasts are estimates, not promises.</td></tr>\
         </table></td></tr></table></body></html>",
        title = escape(&layout.subject),
        preview = escape(&layout.tagline),
        upper = escape(&name.to_uppercase()),
        edition = eyebrow(&c, &edition),
        headline = escape(&layout.headline),
        name = escape(name),
        page = c.page,
        card = c.card,
        fg = c.fg,
        muted = c.muted,
        border = c.border,
        contrast = c.contrast,
        on_contrast = c.on_contrast,
    )
}
