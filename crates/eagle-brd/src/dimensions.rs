//! The `<dimension>` elements of a board. Evidence: docs/eagle/format-notes.md, "Dimensions".
use super::*;
use copper::Attrs;

/// The most dimensions of one board that are kept.
const LIMIT: usize = 10_000;
/// How far two saved places may be apart and still be the same, in mm.
const SAME: f64 = 0.001;
/// The largest text size and line width, in mm.
const MAX_SIZE: f64 = 1_000.0;
/// The stroke of a text that states no ratio, in percent of its height, as for other texts.
const RATIO: f64 = 8.0;
/// The angle between an arrowhead wing and its line, as KiCad 10.0.9 draws it.
const WING_DEG: f64 = 27.5;
/// The text's center beyond the dimension line, as a multiple of the text size. KiCad 10.0.9
/// places it there on our `k10-dimension-arrows`.
const TEXT_GAP: f64 = 1.15;
/// The codes of [`DimensionFormat::units`]. On our KiCad boards, 0 words a length in inches and 3
/// words it in millimeters.
const INCH: u8 = 0;
const MILLIMETER: u8 = 3;
/// The most settings that one note names, and the longest name it repeats.
const MAX_NAMES: usize = 8;
const MAX_NAME: usize = 32;

/// The dimensions as saved, with their three points.
#[derive(Default)]
pub(super) struct Saved {
    kept: Vec<(Attrs, [Point; 3])>,
    past_limit: usize,
}

/// What the notes count.
#[derive(Default)]
struct Tally {
    drawn: usize,
    no_width: usize,
    no_ratio: usize,
    no_unit: usize,
    more: usize,
    names: BTreeSet<String>,
}

fn add(n: &mut usize) {
    *n = n.saturating_add(1);
}

fn short(s: &str) -> String {
    s.chars().take(MAX_NAME).collect()
}

/// A dimension whose points and stated sizes are understood.
struct Measured {
    from: Point,
    to: Point,
    /// The unit vector from `from` to `to`.
    along: Point,
    length: f64,
    /// The place of the dimension line, to the right of `along`.
    height: f64,
    upright: bool,
    size: f64,
    /// The width of the text's strokes.
    pen: f64,
    line_width: Option<f64>,
}

fn size(a: &Attrs, key: &str) -> Result<Option<f64>, ()> {
    match a.get(key) {
        None => Ok(None),
        Some(s) => match num(s) {
            Ok(v) if (0.0..=MAX_SIZE).contains(&v) => Ok(Some(v)),
            _ => Err(()),
        },
    }
}

fn measure(a: &Attrs, [from, to, place]: [Point; 3]) -> Result<Measured, &'static str> {
    if a.contains_key("dtype") {
        return Err("our sources do not show what its type measures");
    }
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let length = dx.hypot(dy);
    if length <= SAME {
        return Err("its two ends are at one place");
    }
    let upright = dx.abs() <= SAME;
    if !upright && dy.abs() > SAME {
        return Err("our sources do not show what one with slanted ends measures");
    }
    let along = Point {
        x: dx / length,
        y: dy / length,
    };
    let (px, py) = (place.x - from.x, place.y - from.y);
    if (px * along.x + py * along.y - length / 2.0).abs() > SAME {
        return Err(
            "its third point is not beside the middle, and our sources do not show what that means",
        );
    }
    let text = "its text size or stroke is missing or cannot be read";
    let size_mm = size(a, "textsize")
        .ok()
        .flatten()
        .filter(|v| *v > 0.0)
        .ok_or(text)?;
    let ratio = size(a, "textratio").map_err(|()| text)?.unwrap_or(RATIO);
    if ratio <= 0.0 || ratio > 100.0 {
        return Err(text);
    }
    let line_width = size(a, "width").map_err(|()| "its line width cannot be read")?;
    Ok(Measured {
        from,
        to,
        along,
        length,
        height: px * along.y - py * along.x,
        upright,
        size: size_mm,
        pen: size_mm * ratio / 100.0,
        line_width: line_width.filter(|w| *w > 0.0),
    })
}

/// A length as KiCad 10.0.9 words it with four decimals and no zeros at the end.
fn worded(value: f64) -> String {
    let text = format!("{value:.4}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

impl Measured {
    /// The point `along` mm from `from` toward `to`, and `right` mm to the right of that way.
    fn at(&self, along: f64, right: f64) -> Point {
        Point {
            x: self.from.x + self.along.x * along + self.along.y * right,
            y: self.from.y + self.along.y * along - self.along.x * right,
        }
    }

    /// Two extension lines, the dimension line, and an arrowhead of two wings at each end.
    fn lines(&self, arrow: f64) -> [(Point, Point); 7] {
        let beyond = self.height + self.side() * arrow;
        let (sin, cos) = WING_DEG.to_radians().sin_cos();
        let (start, end) = (self.at(0.0, self.height), self.at(self.length, self.height));
        let wing = |tip: f64, way: f64, turn: f64| {
            self.at(tip + way * arrow * cos, self.height + turn * arrow * sin)
        };
        [
            (self.from, self.at(0.0, beyond)),
            (self.to, self.at(self.length, beyond)),
            (start, end),
            (start, wing(0.0, 1.0, 1.0)),
            (start, wing(0.0, 1.0, -1.0)),
            (end, wing(self.length, -1.0, 1.0)),
            (end, wing(self.length, -1.0, -1.0)),
        ]
    }

    /// The side of the measured points that the dimension line is on: 1 for the right.
    fn side(&self) -> f64 {
        if self.height < 0.0 {
            -1.0
        } else {
            1.0
        }
    }
}

impl Saved {
    pub(super) fn capture(&mut self, a: &Attrs) -> Result<(), ReadError> {
        let get = |k: &str| {
            a.get(k)
                .map(String::as_str)
                .ok_or_else(|| invalid(format!("missing {k}")))
        };
        let at = |x: &str, y: &str| {
            Ok::<_, ReadError>(Point {
                x: num(get(x)?)?,
                y: num(get(y)?)?,
            })
        };
        let points = [at("x1", "y1")?, at("x2", "y2")?, at("x3", "y3")?];
        get("layer")?;
        if self.kept.len() < LIMIT {
            self.kept.push((a.clone(), points));
        } else {
            add(&mut self.past_limit);
        }
        Ok(())
    }

    /// Draws each dimension that is understood, and records what it measures. `ids` and
    /// `drawings` are those of [`layers::Prepared`].
    pub(super) fn draw(self, ids: &[u8], drawings: &BTreeSet<usize>, out: &mut ReadOutcome) {
        let mut tally = Tally::default();
        for (a, points) in &self.kept {
            let placed = measure(a, *points).and_then(|m| {
                silk::layer(a, false, ids, drawings, out)
                    .ok()
                    .filter(|i| {
                        out.board.layers.get(*i).is_some_and(|l| {
                            matches!(l.kind, LayerKind::Silkscreen | LayerKind::Other)
                        })
                    })
                    .map(|layer| (m, layer))
                    .ok_or("we draw no dimensions on this layer")
            });
            match placed {
                Ok((m, layer)) => draw_one(a, &m, layer, &mut tally, out),
                Err(why) => {
                    let [p, q, r] = points;
                    note(
                        &mut out.notes,
                        Severity::Dropped,
                        format!(
                            "1 dimension annotation on layer {}: reference points {:?} mm; type {}; omitted: {why}",
                            short(a.get("layer").map(String::as_str).unwrap_or_default()),
                            [p.x, p.y, q.x, q.y, r.x, r.y],
                            short(a.get("dtype").map(String::as_str).unwrap_or("unspecified")),
                        ),
                    );
                }
            }
        }
        tally.notes(self.past_limit, &mut out.notes);
    }
}

fn draw_one(a: &Attrs, m: &Measured, layer: usize, tally: &mut Tally, out: &mut ReadOutcome) {
    add(&mut tally.drawn);
    if m.line_width.is_none() {
        add(&mut tally.no_width);
    }
    if !a.contains_key("textratio") {
        add(&mut tally.no_ratio);
    }
    let unit = a.get("unit").map(String::as_str);
    if unit.is_none() {
        add(&mut tally.no_unit);
    }
    let mut more = false;
    for (key, value) in a {
        let known = match key.as_str() {
            "x1" | "y1" | "x2" | "y2" | "x3" | "y3" | "layer" | "textsize" | "textratio"
            | "width" => true,
            "unit" => value == "inch",
            _ => false,
        };
        if !known {
            more = true;
            if tally.names.len() < MAX_NAMES {
                tally.names.insert(short(key));
            }
        }
    }
    if more {
        add(&mut tally.more);
    }
    let line_width = m.line_width.unwrap_or(m.pen);
    let arrow = m.size / 2.0;
    let first = out.board.graphics.len();
    out.board
        .graphics
        .extend(m.lines(arrow).map(|(from, to)| Graphic::Line {
            layer,
            from,
            to,
            width: line_width,
            owner: None,
        }));
    let (units, value) = if unit == Some("inch") {
        (INCH, m.length / 25.4)
    } else {
        (MILLIMETER, m.length)
    };
    let text = out.board.texts.len();
    out.board.texts.push(Text {
        layer,
        at: m.at(m.length / 2.0, m.height + m.side() * m.size * TEXT_GAP),
        content: worded(value),
        height: m.size,
        width: None,
        rotation_deg: if m.upright { 90.0 } else { 0.0 },
        mirrored: false,
        anchor: TextAnchor {
            horizontal: HorizontalAnchor::Center,
            vertical: VerticalAnchor::Center,
        },
        font: TextFont::Stroke {
            width: m.pen,
            font: StrokeFont::Default,
        },
        component: None,
        knockout: false,
        knockout_margin: None,
        knockout_shape: None,
        knockout_frame: None,
        line_pitch: None,
        wrap_width: None,
    });
    out.board.dimensions.push(Dimension {
        kind: DimensionKind::Aligned,
        layer,
        from: m.from,
        to: m.to,
        height: m.height,
        line_width,
        arrow_length: arrow,
        extension_height: arrow,
        keep_text_aligned: true,
        format: Some(DimensionFormat {
            units,
            precision: 4,
            suppress_zeroes: true,
            ..DimensionFormat::default()
        }),
        graphics: (first..out.board.graphics.len()).collect(),
        text: Some(text),
        ..Dimension::default()
    });
}

impl Tally {
    fn notes(self, past_limit: usize, notes: &mut Vec<Note>) {
        // The first is worded as in the KiCad reader: the KiCad writer knows it, and leaves it out
        // when it writes real dimensions.
        for (n, severity, words) in [
            (
                self.drawn,
                Severity::Warning,
                "dimension(s) are drawn as lines, arrows, and text that do not follow the board when it changes",
            ),
            (
                self.drawn,
                Severity::Info,
                "dimension(s) have arrows, extension lines, letters, and a number of decimals that we chose; the number is computed from the saved points",
            ),
            (
                self.no_width,
                Severity::Info,
                "dimension(s) state no line width: their lines are as wide as the strokes of their text",
            ),
            (
                self.no_ratio,
                Severity::Info,
                "dimension(s) state no text ratio: the strokes are 8 percent of the text size, which we have not verified",
            ),
            (
                self.no_unit,
                Severity::Info,
                "dimension(s) state no unit: the number is in millimeters",
            ),
            (
                past_limit,
                Severity::Dropped,
                "dimension(s) omitted: the board has more than we keep",
            ),
        ] {
            if n > 0 {
                note(notes, severity, format!("{n} {words}"));
            }
        }
        if self.more > 0 {
            note(
                notes,
                Severity::Dropped,
                format!(
                    "{} dimension(s) have settings that our sources do not explain, which are omitted: {}",
                    self.more,
                    english_list(
                        &self.names.into_iter().collect::<Vec<_>>(),
                        Conjunction::And
                    )
                ),
            );
        }
    }
}
