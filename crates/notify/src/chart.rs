//! The daily email's charts as pictures, drawn by the rules of the app's
//! own charts (`app/ui/src/ds/charts`): five grid lines on the app's round
//! axis, lines two pixels wide that run smooth, straight, stepped or
//! dashed, bars with a tenth of the band free on each side and rounded
//! tops, an unfinished last bar lighter, all in the app's colours for the
//! dark or the light look. The picture is the plot only, at twice the size
//! it is shown at; the axis figures, the labels under it and the legend
//! are text in the email around it (`spending_email::page`), placed by the
//! same axis, so they stay sharp and in the reader's typeface.

use this_is_giedrius_core::spending_email::page::{PLOT_EDGE, PLOT_HEIGHT};
use this_is_giedrius_types::notify::{ChartKind, ChartLine, ChartSeries, EmailChart, Palette, Rgb};
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Stroke, StrokeDash,
    Transform,
};

/// The picture's size: twice what it is shown at.
pub const WIDTH: u32 = 1040;
pub const HEIGHT: u32 = PLOT_HEIGHT * 2;
/// Free above the top grid line and under the bottom one, so the axis
/// figures beside them can sit centred on the lines.
const EDGE: f32 = (PLOT_EDGE * 2) as f32;
/// A line's width, and a dashed one's (the app's 2 and 1.5, doubled).
const LINE: f32 = 4.0;
const DASHED: f32 = 3.0;
/// The app's "5 4" dashes, doubled.
const DASH: [f32; 2] = [10.0, 8.0];
/// The widest a bar gets (the app's 32, doubled) and its top corners.
const BAR_MAX: f32 = 64.0;
const BAR_RADIUS: f32 = 8.0;
/// How much of its colour an unfinished last bar keeps.
const PARTIAL: u8 = 115;
/// The fill under a line of an area chart (the app's 0.15).
const AREA: u8 = 38;

fn paint(rgb: Rgb, alpha: u8) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color_rgba8(rgb.0, rgb.1, rgb.2, alpha);
    paint.anti_alias = true;
    paint
}

fn stroke(width: f32, dashed: bool) -> Stroke {
    Stroke {
        width,
        line_cap: LineCap::Butt,
        line_join: LineJoin::Round,
        dash: dashed
            .then(|| StrokeDash::new(DASH.to_vec(), 0.0))
            .flatten(),
        ..Stroke::default()
    }
}

/// An upright bar between two levels, the end away from zero rounded when
/// `round`.
fn bar(x: f32, width: f32, from: f32, to: f32, round: bool) -> Option<Path> {
    let (top, bottom) = (from.min(to), from.max(to));
    let r = if round {
        BAR_RADIUS.min(width / 2.0).min(bottom - top)
    } else {
        0.0
    };
    let mut path = PathBuilder::new();
    if to <= from {
        // Upwards: round the top.
        path.move_to(x, bottom);
        path.line_to(x, top + r);
        path.quad_to(x, top, x + r, top);
        path.line_to(x + width - r, top);
        path.quad_to(x + width, top, x + width, top + r);
        path.line_to(x + width, bottom);
    } else {
        path.move_to(x, top);
        path.line_to(x, bottom - r);
        path.quad_to(x, bottom, x + r, bottom);
        path.line_to(x + width - r, bottom);
        path.quad_to(x + width, bottom, x + width, bottom - r);
        path.line_to(x + width, top);
    }
    path.close();
    path.finish()
}

/// The path through one unbroken run of points in a line's style: the
/// app's `join`, its smooth curve included (Catmull-Rom to Bézier, kept
/// inside the two points' range).
fn join(points: &[(f32, f32)], line: ChartLine) -> Option<Path> {
    let mut path = PathBuilder::new();
    path.move_to(points[0].0, points[0].1);
    match line {
        ChartLine::Straight | ChartLine::Dashed => {
            for p in &points[1..] {
                path.line_to(p.0, p.1);
            }
        }
        ChartLine::Step => {
            let mut level = points[0].1;
            for p in &points[1..] {
                path.line_to(p.0, level);
                path.line_to(p.0, p.1);
                level = p.1;
            }
        }
        ChartLine::Smooth => {
            for i in 1..points.len() {
                let p1 = points[i - 1];
                let p0 = if i >= 2 { points[i - 2] } else { p1 };
                let p2 = points[i];
                let p3 = points.get(i + 1).copied().unwrap_or(p2);
                let (lo, hi) = (p1.1.min(p2.1), p1.1.max(p2.1));
                path.cubic_to(
                    p1.0 + (p2.0 - p0.0) / 6.0,
                    (p1.1 + (p2.1 - p0.1) / 6.0).clamp(lo, hi),
                    p2.0 - (p3.0 - p1.0) / 6.0,
                    (p2.1 - (p3.1 - p1.1) / 6.0).clamp(lo, hi),
                    p2.0,
                    p2.1,
                );
            }
        }
    }
    path.finish()
}

/// The unbroken runs of a series' points; a missing value ends a run.
fn runs(points: &[Option<(f32, f32)>]) -> Vec<Vec<(f32, f32)>> {
    let mut out = Vec::new();
    let mut run = Vec::new();
    for point in points {
        match point {
            Some(p) => run.push(*p),
            None if !run.is_empty() => out.push(std::mem::take(&mut run)),
            None => {}
        }
    }
    if !run.is_empty() {
        out.push(run);
    }
    out
}

struct Plot<'a> {
    pixmap: Pixmap,
    palette: &'a Palette,
    start: f64,
    span: f64,
}

impl Plot<'_> {
    fn y(&self, value: f64) -> f32 {
        let height = HEIGHT as f32 - 2.0 * EDGE;
        EDGE + height - ((value - self.start) / self.span) as f32 * height
    }

    fn stroke(&mut self, path: Option<Path>, rgb: Rgb, width: f32, dashed: bool) {
        if let Some(path) = path {
            self.pixmap.stroke_path(
                &path,
                &paint(rgb, 255),
                &stroke(width, dashed),
                Transform::identity(),
                None,
            );
        }
    }

    fn fill(&mut self, path: Option<Path>, rgb: Rgb, alpha: u8) {
        if let Some(path) = path {
            self.pixmap.fill_path(
                &path,
                &paint(rgb, alpha),
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }

    /// One series as a line through `points`: its runs, a lone point as a
    /// dot, the last stretch dashed when it is unfinished, and the fill
    /// under it for an area chart.
    fn line(
        &mut self,
        series: &ChartSeries,
        points: &[Option<(f32, f32)>],
        partial: bool,
        area: bool,
    ) {
        let rgb = series.color.rgb(self.palette);
        let dashed = series.line == ChartLine::Dashed;
        let width = if dashed { DASHED } else { LINE };
        let cut = if partial && points.len() > 1 {
            points.len() - 1
        } else {
            points.len()
        };
        for run in runs(&points[..cut]) {
            if run.len() == 1 {
                let mut dot = PathBuilder::new();
                dot.push_circle(run[0].0, run[0].1, LINE);
                self.fill(dot.finish(), rgb, 255);
                continue;
            }
            if area {
                let base = self.y(0.0);
                let mut shape = PathBuilder::new();
                shape.move_to(run[0].0, base);
                for p in &run {
                    shape.line_to(p.0, p.1);
                }
                shape.line_to(run[run.len() - 1].0, base);
                shape.close();
                self.fill(shape.finish(), rgb, AREA);
            }
            self.stroke(join(&run, series.line), rgb, width, dashed);
        }
        if cut < points.len()
            && let (Some(a), Some(b)) = (points[cut - 1], points[cut])
        {
            self.stroke(join(&[a, b], series.line), rgb, width, true);
        }
    }
}

/// `chart` as a PNG in `palette`'s look. A rows chart has no picture: it
/// is table cells in the email.
pub fn png(chart: &EmailChart, palette: &Palette) -> Result<Vec<u8>, String> {
    let mut pixmap = Pixmap::new(WIDTH, HEIGHT).ok_or("the chart has no size")?;
    let back = palette.card_strong;
    pixmap.fill(Color::from_rgba8(back.0, back.1, back.2, 255));
    let (start, end, ticks) = chart.axis();
    let mut plot = Plot {
        pixmap,
        palette,
        start,
        span: (end - start).max(f64::EPSILON),
    };
    let width = WIDTH as f32;
    for tick in &ticks {
        let y = plot.y(*tick).round();
        let mut line = PathBuilder::new();
        line.move_to(0.0, y);
        line.line_to(width, y);
        plot.stroke(line.finish(), palette.chart_grid, 2.0, false);
    }
    let n = chart.labels.len().max(1);
    let last = n - 1;
    match chart.kind {
        ChartKind::Rows => {}
        ChartKind::Bars => {
            let band = width / n as f32;
            let group = band * 0.8;
            let count = if chart.stacked {
                1
            } else {
                chart.series.len().max(1)
            };
            let each = (group / count as f32).min(BAR_MAX);
            let left = |i: usize| band * i as f32 + (band - each * count as f32) / 2.0;
            for i in 0..n {
                let alpha = if chart.partial_last && i == last {
                    PARTIAL
                } else {
                    255
                };
                let (mut up, mut down) = (0.0_f64, 0.0_f64);
                // The topmost piece of a stack is the one that is rounded.
                let top_piece = chart
                    .series
                    .iter()
                    .rposition(|s| s.values.get(i).copied().flatten().is_some_and(|v| v > 0.0));
                for (k, series) in chart.series.iter().enumerate() {
                    let Some(value) = series.values.get(i).copied().flatten() else {
                        continue;
                    };
                    if value == 0.0 {
                        continue;
                    }
                    let rgb = series.color.rgb(palette);
                    let shape = if chart.stacked {
                        let from = if value > 0.0 { up } else { down };
                        if value > 0.0 {
                            up += value
                        } else {
                            down += value
                        }
                        bar(
                            left(i),
                            each,
                            plot.y(from),
                            plot.y(from + value),
                            value < 0.0 || top_piece == Some(k),
                        )
                    } else {
                        bar(
                            left(i) + each * k as f32,
                            each,
                            plot.y(0.0),
                            plot.y(value),
                            true,
                        )
                    };
                    plot.fill(shape, rgb, alpha);
                }
            }
            for series in &chart.lines {
                let points: Vec<_> = (0..n)
                    .map(|i| {
                        series
                            .values
                            .get(i)
                            .copied()
                            .flatten()
                            .map(|v| (band * (i as f32 + 0.5), plot.y(v)))
                    })
                    .collect();
                // A level across the whole chart (a plan, an average) runs
                // from edge to edge, not from the first bar's middle.
                let level = series.line == ChartLine::Dashed
                    && points.iter().all(Option::is_some)
                    && points
                        .windows(2)
                        .all(|w| w[0].map(|p| p.1) == w[1].map(|p| p.1));
                if level && let Some(Some(first)) = points.first() {
                    let mut line = PathBuilder::new();
                    line.move_to(0.0, first.1);
                    line.line_to(width, first.1);
                    let rgb = series.color.rgb(palette);
                    plot.stroke(line.finish(), rgb, DASHED, true);
                } else {
                    plot.line(series, &points, chart.partial_last, false);
                }
            }
        }
        ChartKind::Line => {
            // Half a line's width in from each side, so the ends are whole.
            let inner = width - LINE;
            let x = |i: usize| {
                if n == 1 {
                    width / 2.0
                } else {
                    LINE / 2.0 + i as f32 / last as f32 * inner
                }
            };
            if let Some((at, _)) = &chart.marker {
                let mut line = PathBuilder::new();
                line.move_to(x(*at), EDGE);
                line.line_to(x(*at), HEIGHT as f32 - EDGE);
                plot.stroke(line.finish(), palette.fg_muted, 2.0, true);
            }
            // The first series is drawn last, on top.
            for series in chart.series.iter().rev() {
                let points: Vec<_> = (0..n)
                    .map(|i| {
                        series
                            .values
                            .get(i)
                            .copied()
                            .flatten()
                            .map(|v| (x(i), plot.y(v)))
                    })
                    .collect();
                plot.line(series, &points, chart.partial_last, chart.area);
            }
        }
    }
    plot.pixmap.encode_png().map_err(|e| e.to_string())
}
