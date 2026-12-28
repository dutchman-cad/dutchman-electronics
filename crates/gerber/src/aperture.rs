//! Apertures: the standard templates (Layer Format 4.4) and aperture macros (4.5), each turned
//! into the areas it flashes, about its own origin.

use std::collections::HashMap;

use board_model::crossings::CrossingBudget;
use board_model::Point;

use crate::shape::{self, pt, Area, Transform};

/// The most words (primitives and variable definitions) one macro may have.
const MAX_MACRO_WORDS: usize = 10_000;
/// Most area and contour segments accumulated by one macro instantiation.
const MAX_MACRO_SEGMENTS: usize = 1_000_000;
/// The most macro text (bytes of all words, once per aperture made from them) the files of a set
/// may work out. An aperture may be defined again and again, and one of zero size costs nothing of
/// the limit on geometry. 100,000 apertures of a 5,000-byte macro are within it.
const MAX_MACRO_TEXT: usize = 500_000_000;
/// The most points the macros of a set that erase a part of their own shape may take to draw.
const MAX_MACRO_POINTS: usize = 60_000_000;
/// The most nested brackets and unary signs in one macro expression.
const MAX_EXPRESSION_DEPTH: usize = 64;
/// The most operators one macro expression may chain. A long chain builds a deep tree that
/// evaluating and freeing walk recursively, so it is bounded like nesting.
const MAX_EXPRESSION_OPERATORS: usize = 256;
/// The most vertices an outline primitive may have (the Layer Format's own limit, 4.5.1.6).
const MAX_OUTLINE_VERTICES: usize = 5000;
/// The most crossings that the outline primitives of all files of a set may have. One outline of
/// 5,000 vertices could cross itself 12 million times, and each flash would repeat them.
const MAX_OUTLINE_CROSSINGS: usize = 1000;
/// The highest macro variable number.
const MAX_VARIABLE: u32 = 10_000;
/// The most rings a moiré primitive may draw.
const MAX_MOIRE_RINGS: usize = 1000;

/// A defined aperture.
#[derive(Clone, Debug)]
pub(crate) enum Aperture {
    /// A circle, the only aperture a draw may use as it is.
    Circle {
        diameter: f64,
        hole: Option<f64>,
    },
    Rectangle {
        x: f64,
        y: f64,
        hole: Option<f64>,
    },
    Obround {
        x: f64,
        y: f64,
        hole: Option<f64>,
    },
    Polygon {
        diameter: f64,
        vertices: u32,
        rotation_deg: f64,
        hole: Option<f64>,
    },
    /// A macro aperture, its areas already worked out from the AD values.
    Macro(Vec<Area>),
    /// A block aperture (AB): its objects, by index into the reader's block list.
    Block(usize),
}

fn hole_area(outer: board_model::Contour, hole: Option<f64>) -> Area {
    Area {
        outer,
        holes: hole
            .filter(|d| *d > 0.0)
            .map(|d| shape::circle(Point::default(), d / 2.0))
            .into_iter()
            .collect(),
    }
}

impl Aperture {
    /// The areas a flash of this aperture makes about its origin, before any transformation.
    /// Empty for a zero-size circle. `None` for a block.
    pub(crate) fn areas(&self) -> Option<Vec<Area>> {
        let o = Point::default();
        Some(match *self {
            Aperture::Circle { diameter, hole } => {
                if diameter <= 0.0 {
                    Vec::new()
                } else {
                    vec![hole_area(shape::circle(o, diameter / 2.0), hole)]
                }
            }
            Aperture::Rectangle { x, y, hole } => vec![hole_area(shape::rectangle(o, x, y), hole)],
            Aperture::Obround { x, y, hole } => {
                let r = x.min(y) / 2.0;
                let d = (x.max(y) - x.min(y)) / 2.0;
                let (a, b) = if x >= y {
                    (pt(-d, 0.0), pt(d, 0.0))
                } else {
                    (pt(0.0, -d), pt(0.0, d))
                };
                vec![hole_area(shape::stadium(a, b, r), hole)]
            }
            Aperture::Polygon {
                diameter,
                vertices,
                rotation_deg,
                hole,
            } => vec![hole_area(
                regular_polygon(o, diameter / 2.0, vertices, rotation_deg),
                hole,
            )],
            Aperture::Macro(ref areas) => areas.clone(),
            Aperture::Block(_) => return None,
        })
    }
}

fn regular_polygon(center: Point, r: f64, n: u32, rotation_deg: f64) -> board_model::Contour {
    let points: Vec<Point> = (0..n)
        .map(|k| {
            let deg = rotation_deg + 360.0 * f64::from(k) / f64::from(n);
            shape::on_circle(center, r, deg)
        })
        .collect();
    shape::polygon(&points)
}

/// Reads the parameters of a standard template call (`C,0.5X0.25`): the decimals after the
/// comma, split at `X`.
pub(crate) fn standard(name: &str, params: &[f64]) -> Result<Aperture, String> {
    let get = |i: usize| params.get(i).copied();
    let positive = |v: Option<f64>, what: &str| match v {
        Some(v) if v > 0.0 && v.is_finite() => Ok(v),
        _ => Err(format!("aperture {name}: {what} must be a positive number")),
    };
    let hole = |i: usize| -> Result<Option<f64>, String> {
        match get(i) {
            None => Ok(None),
            Some(h) if h > 0.0 && h.is_finite() => Ok(Some(h)),
            Some(_) => Err(format!("aperture {name}: its hole must be positive")),
        }
    };
    let ap = match name {
        "C" => {
            let diameter = match get(0) {
                Some(d) if d >= 0.0 && d.is_finite() => d,
                _ => return Err("aperture C: its diameter must be 0 or more".into()),
            };
            if params.len() > 2 {
                return Err("aperture C: too many parameters".into());
            }
            Aperture::Circle {
                diameter,
                hole: hole(1)?,
            }
        }
        "R" | "O" => {
            if params.len() > 3 {
                return Err(format!("aperture {name}: too many parameters"));
            }
            let x = positive(get(0), "its X size")?;
            let y = positive(get(1), "its Y size")?;
            if name == "R" {
                Aperture::Rectangle {
                    x,
                    y,
                    hole: hole(2)?,
                }
            } else {
                Aperture::Obround {
                    x,
                    y,
                    hole: hole(2)?,
                }
            }
        }
        "P" => {
            if params.len() > 4 {
                return Err("aperture P: too many parameters".into());
            }
            let diameter = positive(get(0), "its diameter")?;
            let vertices = match get(1) {
                Some(n) if (3.0..=12.0).contains(&n) && n.fract() == 0.0 => n as u32,
                _ => return Err("aperture P: it must have 3 to 12 vertices".into()),
            };
            let rotation_deg = get(2).unwrap_or(0.0);
            if !rotation_deg.is_finite() {
                return Err("aperture P: its rotation is not a number".into());
            }
            Aperture::Polygon {
                diameter,
                vertices,
                rotation_deg,
                hole: hole(3)?,
            }
        }
        _ => return Err(format!("no standard aperture named {name}")),
    };
    Ok(ap)
}

// ---------------------------------------------------------------------------------------------
// Aperture macros
// ---------------------------------------------------------------------------------------------

/// An arithmetic expression of a macro (4.5.4).
#[derive(Clone, Debug, PartialEq)]
enum Expr {
    Number(f64),
    Variable(u32),
    Negate(Box<Expr>),
    Binary(Box<Expr>, char, Box<Expr>),
}

impl Expr {
    fn value(&self, vars: &HashMap<u32, f64>) -> f64 {
        match self {
            Expr::Number(v) => *v,
            // Undefined variables are 0 (4.5.4.2).
            Expr::Variable(n) => vars.get(n).copied().unwrap_or(0.0),
            Expr::Negate(e) => -e.value(vars),
            Expr::Binary(a, op, b) => {
                let (a, b) = (a.value(vars), b.value(vars));
                match op {
                    '+' => a + b,
                    '-' => a - b,
                    'x' => a * b,
                    _ => a / b,
                }
            }
        }
    }
}

struct Parser<'a> {
    text: &'a [u8],
    at: usize,
    depth: usize,
    operators: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<u8> {
        self.text.get(self.at).copied()
    }

    fn deeper(&mut self) -> Result<(), String> {
        self.depth += 1;
        if self.depth > MAX_EXPRESSION_DEPTH {
            return Err(format!(
                "a macro expression nests deeper than {MAX_EXPRESSION_DEPTH}"
            ));
        }
        Ok(())
    }

    fn operator(&mut self) -> Result<(), String> {
        self.operators += 1;
        if self.operators > MAX_EXPRESSION_OPERATORS {
            return Err(format!(
                "a macro expression has more than {MAX_EXPRESSION_OPERATORS} operators"
            ));
        }
        Ok(())
    }

    fn expression(&mut self) -> Result<Expr, String> {
        self.deeper()?;
        let mut e = self.term()?;
        while let Some(op @ (b'+' | b'-')) = self.peek() {
            self.at += 1;
            self.operator()?;
            let rhs = self.term()?;
            e = Expr::Binary(Box::new(e), char::from(op), Box::new(rhs));
        }
        self.depth -= 1;
        Ok(e)
    }

    fn term(&mut self) -> Result<Expr, String> {
        let mut e = self.factor()?;
        loop {
            let op = match self.peek() {
                // The Layer Format writes multiplication as a small x; a capital X is read too.
                Some(b'x' | b'X') => 'x',
                Some(b'/') => '/',
                _ => break,
            };
            self.at += 1;
            self.operator()?;
            let rhs = self.factor()?;
            e = Expr::Binary(Box::new(e), op, Box::new(rhs));
        }
        Ok(e)
    }

    fn factor(&mut self) -> Result<Expr, String> {
        match self.peek() {
            Some(b'+') => {
                self.at += 1;
                self.deeper()?;
                let e = self.factor();
                self.depth -= 1;
                e
            }
            Some(b'-') => {
                self.at += 1;
                self.deeper()?;
                let e = self.factor()?;
                self.depth -= 1;
                Ok(Expr::Negate(Box::new(e)))
            }
            Some(b'(') => {
                self.at += 1;
                let e = self.expression()?;
                if self.peek() != Some(b')') {
                    return Err("a macro expression misses a closing bracket".into());
                }
                self.at += 1;
                Ok(e)
            }
            Some(b'$') => {
                self.at += 1;
                let start = self.at;
                while self.peek().is_some_and(|c| c.is_ascii_digit()) {
                    self.at += 1;
                }
                let n = std::str::from_utf8(self.text.get(start..self.at).unwrap_or(&[]))
                    .ok()
                    .and_then(|s| s.parse::<u32>().ok())
                    .filter(|n| (1..=MAX_VARIABLE).contains(n))
                    .ok_or("a macro variable has no valid number")?;
                Ok(Expr::Variable(n))
            }
            Some(c) if c.is_ascii_digit() || c == b'.' => {
                let start = self.at;
                while self.peek().is_some_and(|c| c.is_ascii_digit() || c == b'.') {
                    self.at += 1;
                }
                let s =
                    std::str::from_utf8(self.text.get(start..self.at).unwrap_or(&[])).unwrap_or("");
                s.parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite())
                    .map(Expr::Number)
                    .ok_or_else(|| format!("{s} is not a number"))
            }
            _ => Err("a macro expression is incomplete".into()),
        }
    }
}

fn parse_expression(text: &str) -> Result<Expr, String> {
    let text: Vec<u8> = text.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    let mut p = Parser {
        text: &text,
        at: 0,
        depth: 0,
        operators: 0,
    };
    let e = p.expression()?;
    if p.at != text.len() {
        return Err(format!(
            "a macro expression has extra characters: {}",
            String::from_utf8_lossy(&text)
        ));
    }
    Ok(e)
}

#[derive(Clone, Debug)]
enum Word {
    Define(u32, Expr),
    Primitive(u32, Vec<Expr>),
}

/// A macro template, as the AM command gives it.
#[derive(Clone, Debug)]
pub(crate) struct Macro {
    words: Vec<Word>,
    /// The bytes of its words: what one aperture made from it takes from [`MacroWork`].
    text: usize,
}

/// The work the apertures made from macros may still take, for all files of a set.
#[derive(Clone, Copy, Debug)]
pub(crate) struct MacroWork {
    text: usize,
    points: usize,
    crossings: CrossingBudget,
    /// How many outline primitives cross themselves and were taken apart.
    crossed: usize,
}

impl MacroWork {
    pub(crate) fn crossed(&self) -> usize {
        self.crossed
    }

    /// An outline primitive as the areas it fills. One that does not cross itself, as the Layer
    /// Format asks (4.5.1.6), stays as it is.
    fn outline(&mut self, outline: Area) -> Result<Vec<Area>, String> {
        let crossing = shape::crossings(&mut self.crossings, &outline.outer)
            .ok_or("primitive 4: its outline crosses itself too many times")?;
        if crossing.is_some() {
            let lobes = shape::every_lobe(&outline.outer)
                .map_err(|_| "a macro's shape could not be worked out")?;
            if let Some(areas) = lobes {
                self.crossed = self.crossed.saturating_add(1);
                return Ok(areas);
            }
        }
        Ok(vec![outline])
    }
}

impl Default for MacroWork {
    fn default() -> Self {
        MacroWork {
            text: MAX_MACRO_TEXT,
            points: MAX_MACRO_POINTS,
            crossings: CrossingBudget::of(MAX_OUTLINE_CROSSINGS),
            crossed: 0,
        }
    }
}

/// Reads the words of an AM command after its name (each word without its `*`).
pub(crate) fn parse_macro(words: &[&str]) -> Result<Macro, String> {
    if words.len() > MAX_MACRO_WORDS {
        return Err(format!("a macro has more than {MAX_MACRO_WORDS} words"));
    }
    let mut out = Vec::new();
    for word in words {
        let word = word.trim();
        if word.is_empty() {
            continue;
        }
        // A comment primitive: code 0 and then a space or nothing (4.5.1.2).
        if word == "0" || word.starts_with("0 ") {
            continue;
        }
        if let Some(rest) = word.strip_prefix('$') {
            let (name, expr) = rest
                .split_once('=')
                .ok_or_else(|| format!("macro word {word} is not understood"))?;
            let n = name
                .trim()
                .parse::<u32>()
                .ok()
                .filter(|n| (1..=MAX_VARIABLE).contains(n))
                .ok_or_else(|| format!("macro word {word} defines no valid variable"))?;
            out.push(Word::Define(n, parse_expression(expr)?));
            continue;
        }
        let mut parts = word.split(',');
        let code = parts
            .next()
            .and_then(|c| c.trim().parse::<u32>().ok())
            .ok_or_else(|| format!("macro word {word} has no primitive code"))?;
        let params = parts.map(parse_expression).collect::<Result<Vec<_>, _>>()?;
        out.push(Word::Primitive(code, params));
    }
    let text = words
        .iter()
        .fold(0usize, |n, word| n.saturating_add(word.len()));
    Ok(Macro { words: out, text })
}

impl Macro {
    /// The areas of an aperture made from this macro with the AD values `values`. Takes the work
    /// from `work`, also when the aperture turns out to be empty.
    pub(crate) fn instantiate(
        &self,
        values: &[f64],
        work: &mut MacroWork,
    ) -> Result<Vec<Area>, String> {
        self.instantiate_within(values, MAX_MACRO_SEGMENTS, work)
    }

    fn instantiate_within(
        &self,
        values: &[f64],
        limit: usize,
        work: &mut MacroWork,
    ) -> Result<Vec<Area>, String> {
        work.text = work
            .text
            .checked_sub(self.text)
            .ok_or("the apertures made from macros take too much work")?;
        let mut remaining = limit;
        let mut vars: HashMap<u32, f64> = HashMap::new();
        for (i, v) in values.iter().enumerate().take(MAX_VARIABLE as usize) {
            vars.insert(i as u32 + 1, *v);
        }
        let mut parts: Vec<(bool, Area)> = Vec::new();
        for word in &self.words {
            match word {
                Word::Define(n, e) => {
                    let v = e.value(&vars);
                    if vars.insert(*n, v).is_some() {
                        return Err(format!("macro variable ${n} is defined twice"));
                    }
                }
                Word::Primitive(code, params) => {
                    let values: Vec<f64> = params.iter().map(|e| e.value(&vars)).collect();
                    if values.iter().any(|v| !v.is_finite()) {
                        return Err(format!("primitive {code} has a value that is not a number"));
                    }
                    let mut generated = primitive(*code, &values)?;
                    // Only the outline primitive takes its corners from the file.
                    if *code == 4 {
                        let mut outlines = Vec::new();
                        for (on, area) in generated {
                            outlines.extend(work.outline(area)?.into_iter().map(|a| (on, a)));
                        }
                        generated = outlines;
                    }
                    let cost = generated.iter().fold(0usize, |n, (_, area)| {
                        std::iter::once(&area.outer)
                            .chain(&area.holes)
                            .fold(n, |n, c| {
                                n.saturating_add(c.segments.len().saturating_add(1))
                            })
                    });
                    remaining = remaining
                        .checked_sub(cost)
                        .ok_or("macro geometry resource limit exceeded")?;
                    parts.extend(generated);
                }
            }
        }
        if parts.iter().all(|(on, _)| *on) {
            return Ok(parts.into_iter().map(|(_, a)| a).collect());
        }
        // Exposure off erases what the macro made before it (4.5.2).
        let objects: Vec<(bool, &Area)> = parts.iter().map(|(on, a)| (*on, a)).collect();
        work.points = work
            .points
            .checked_sub(shape::points_to_render(&objects))
            .ok_or("the apertures made from macros take too much work")?;
        shape::render(&objects).map_err(|_| "a macro's shape could not be worked out".into())
    }
}

fn exposure(v: f64, code: u32) -> Result<bool, String> {
    if v == 0.0 {
        Ok(false)
    } else if v == 1.0 {
        Ok(true)
    } else {
        Err(format!("primitive {code}: exposure must be 0 or 1"))
    }
}

/// Turns about the macro's origin.
fn turned(area: Area, rotation_deg: f64) -> Area {
    if rotation_deg == 0.0 {
        return area;
    }
    area.transformed(&Transform {
        rotation_deg,
        ..Transform::default()
    })
}

fn count(v: f64, code: u32, what: &str) -> Result<usize, String> {
    if v >= 0.0 && v.fract() == 0.0 && v <= 1e9 {
        Ok(v as usize)
    } else {
        Err(format!("primitive {code}: {what} must be a whole number"))
    }
}

fn primitive(code: u32, v: &[f64]) -> Result<Vec<(bool, Area)>, String> {
    let need = |n: usize| -> Result<(), String> {
        if v.len() < n {
            Err(format!("primitive {code} has too few parameters"))
        } else {
            Ok(())
        }
    };
    let get = |i: usize| v.get(i).copied().unwrap_or(0.0);
    let solid = Area::solid;
    Ok(match code {
        // Circle: exposure, diameter, center x, center y, [rotation].
        1 => {
            need(4)?;
            let on = exposure(get(0), code)?;
            let d = get(1);
            if d < 0.0 {
                return Err("primitive 1: negative diameter".into());
            }
            if d == 0.0 {
                return Ok(Vec::new());
            }
            let a = solid(shape::circle(pt(get(2), get(3)), d / 2.0));
            vec![(on, turned(a, get(4)))]
        }
        // Vector line (20, and the deprecated 2): exposure, width, start, end, rotation.
        2 | 20 => {
            need(7)?;
            let on = exposure(get(0), code)?;
            let w = get(1);
            let (a, b) = (pt(get(2), get(3)), pt(get(4), get(5)));
            let len = shape::dist(a, b);
            if w <= 0.0 || len <= shape::SAME {
                return Ok(Vec::new());
            }
            let (nx, ny) = ((b.y - a.y) / len * w / 2.0, -(b.x - a.x) / len * w / 2.0);
            let c = shape::polygon(&[
                pt(a.x + nx, a.y + ny),
                pt(b.x + nx, b.y + ny),
                pt(b.x - nx, b.y - ny),
                pt(a.x - nx, a.y - ny),
            ]);
            vec![(on, turned(solid(c), get(6)))]
        }
        // Center line: exposure, width, height, center, rotation.
        21 => {
            need(6)?;
            let on = exposure(get(0), code)?;
            let (w, h) = (get(1), get(2));
            if w <= 0.0 || h <= 0.0 {
                return Ok(Vec::new());
            }
            let c = shape::rectangle(pt(get(3), get(4)), w, h);
            vec![(on, turned(solid(c), get(5)))]
        }
        // Lower left line (deprecated): exposure, width, height, lower left corner, rotation.
        22 => {
            need(6)?;
            let on = exposure(get(0), code)?;
            let (w, h) = (get(1), get(2));
            if w <= 0.0 || h <= 0.0 {
                return Ok(Vec::new());
            }
            let c = shape::rectangle(pt(get(3) + w / 2.0, get(4) + h / 2.0), w, h);
            vec![(on, turned(solid(c), get(5)))]
        }
        // Outline: exposure, n, then n + 1 points, rotation.
        4 => {
            need(2)?;
            let on = exposure(get(0), code)?;
            let n = count(get(1), code, "the number of vertices")?;
            if !(1..=MAX_OUTLINE_VERTICES).contains(&n) {
                return Err(format!(
                    "primitive 4 must have 1 to {MAX_OUTLINE_VERTICES} vertices"
                ));
            }
            need(2 + 2 * (n + 1) + 1)?;
            let points: Vec<Point> = (0..=n)
                .map(|i| pt(get(2 + 2 * i), get(3 + 2 * i)))
                .collect();
            let c = shape::polygon(&points);
            if c.segments.len() < 3 {
                return Ok(Vec::new());
            }
            vec![(on, turned(solid(c), get(2 + 2 * (n + 1))))]
        }
        // Polygon: exposure, vertices, center, diameter, rotation.
        5 => {
            need(6)?;
            let on = exposure(get(0), code)?;
            let n = count(get(1), code, "the number of vertices")?;
            if !(3..=12).contains(&n) {
                return Err("primitive 5 must have 3 to 12 vertices".into());
            }
            let d = get(4);
            if d <= 0.0 {
                return Ok(Vec::new());
            }
            let c = regular_polygon(pt(get(2), get(3)), d / 2.0, n as u32, 0.0);
            vec![(on, turned(solid(c), get(5)))]
        }
        // Moiré (deprecated): center, outer diameter, ring thickness, gap, rings, crosshair
        // thickness and length, rotation.
        6 => {
            need(9)?;
            let center = pt(get(0), get(1));
            let (mut d, t, gap) = (get(2), get(3), get(4));
            let rings = count(get(5), code, "the number of rings")?;
            if rings > MAX_MOIRE_RINGS {
                return Err(format!("primitive 6 has more than {MAX_MOIRE_RINGS} rings"));
            }
            let mut out = Vec::new();
            for _ in 0..rings {
                if d <= 0.0 || t <= 0.0 {
                    break;
                }
                let inner = d / 2.0 - t;
                let a = Area {
                    outer: shape::circle(center, d / 2.0),
                    holes: if inner > 0.0 {
                        vec![shape::circle(center, inner)]
                    } else {
                        Vec::new()
                    },
                };
                out.push((true, turned(a, get(8))));
                d -= 2.0 * (t + gap);
            }
            let (ct, cl) = (get(6), get(7));
            if ct > 0.0 && cl > 0.0 {
                for (w, h) in [(cl, ct), (ct, cl)] {
                    out.push((true, turned(solid(shape::rectangle(center, w, h)), get(8))));
                }
            }
            out
        }
        // Thermal: center, outer diameter, inner diameter, gap, rotation.
        7 => {
            need(6)?;
            thermal(pt(get(0), get(1)), get(2), get(3), get(4))?
                .into_iter()
                .map(|a| (true, turned(a, get(5))))
                .collect()
        }
        _ => return Err(format!("macro primitive {code} is not defined")),
    })
}

/// The four pieces of a thermal primitive about `center`, before its rotation.
fn thermal(center: Point, outer: f64, inner: f64, gap: f64) -> Result<Vec<Area>, String> {
    if !(outer > inner && inner >= 0.0 && gap >= 0.0 && gap < outer / 2.0) {
        return Err("primitive 7: its sizes do not make a thermal".into());
    }
    let (ro, ri, h) = (outer / 2.0, inner / 2.0, gap / 2.0);
    let off = |x: f64, y: f64| pt(center.x + x, center.y + y);
    let xo = (ro * ro - h * h).sqrt();
    let a0 = h.atan2(xo).to_degrees();
    let mut segments = vec![board_model::Segment::Arc {
        center,
        radius: ro,
        start_deg: a0,
        end_deg: 90.0 - a0,
        clockwise: false,
    }];
    if ri > h * std::f64::consts::SQRT_2 {
        let xi = (ri * ri - h * h).sqrt();
        let b0 = h.atan2(xi).to_degrees();
        segments.push(board_model::Segment::Line {
            from: off(h, xo),
            to: off(h, xi),
        });
        segments.push(board_model::Segment::Arc {
            center,
            radius: ri,
            start_deg: 90.0 - b0,
            end_deg: b0,
            clockwise: true,
        });
        segments.push(board_model::Segment::Line {
            from: off(xi, h),
            to: off(xo, h),
        });
    } else {
        segments.push(board_model::Segment::Line {
            from: off(h, xo),
            to: off(h, h),
        });
        segments.push(board_model::Segment::Line {
            from: off(h, h),
            to: off(xo, h),
        });
    }
    let piece = Area::solid(board_model::Contour { segments });
    Ok((0..4)
        .map(|k| {
            piece.transformed(&Transform {
                rotation_deg: 90.0 * f64::from(k),
                offset: pt(
                    center.x - (center.x * c(k) - center.y * s(k)),
                    center.y - (center.x * s(k) + center.y * c(k)),
                ),
                ..Transform::default()
            })
        })
        .collect())
}

/// Cosine and sine of a quarter turn `k` times, exact.
fn c(k: i32) -> f64 {
    match k.rem_euclid(4) {
        0 => 1.0,
        2 => -1.0,
        _ => 0.0,
    }
}

fn s(k: i32) -> f64 {
    c(k - 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shape::contour_area;

    fn area_of(areas: &[Area]) -> f64 {
        areas
            .iter()
            .map(|a| {
                contour_area(&a.outer).abs()
                    - a.holes.iter().map(|h| contour_area(h).abs()).sum::<f64>()
            })
            .sum()
    }

    // Original hand-written CC0 text: a circle of zero size, and a circle with a smaller one erased.
    #[test]
    fn apertures_made_from_macros_share_one_budget_also_when_empty() {
        let empty = parse_macro(&["1,1,0,0,0"]).expect("reads");
        let mut work = MacroWork {
            text: 20,
            points: 1_000_000,
            crossings: CrossingBudget::default(),
            ..MacroWork::default()
        };
        assert!(empty.instantiate(&[], &mut work).is_ok());
        assert!(empty.instantiate(&[], &mut work).is_ok());
        assert_eq!(work.text, 2);
        assert!(empty
            .instantiate(&[], &mut work)
            .unwrap_err()
            .contains("take too much work"));

        let erased = parse_macro(&["1,1,2,0,0", "1,0,1,0,0"]).expect("reads");
        let mut work = MacroWork::default();
        assert_eq!(erased.instantiate(&[], &mut work).unwrap().len(), 1);
        let used = MAX_MACRO_POINTS - work.points;
        assert!(used > 0);
        work.points = used - 1;
        assert!(erased.instantiate(&[], &mut work).is_err());
    }

    #[test]
    fn repeated_macro_primitives_share_one_geometry_budget() {
        let macro_shape = parse_macro(&["1,1,2,0,0", "1,1,2,0,0"]).unwrap();
        assert_eq!(
            macro_shape
                .instantiate_within(&[], 6, &mut MacroWork::default())
                .unwrap()
                .len(),
            2
        );
        assert!(macro_shape
            .instantiate_within(&[], 5, &mut MacroWork::default())
            .unwrap_err()
            .contains("resource limit"));
    }

    #[test]
    fn excessive_moire_rings_are_refused_instead_of_truncated() {
        let m = parse_macro(&["6,0,0,10000,1,1,1000000000,0,0,0"]).unwrap();
        let error = m.instantiate(&[], &mut MacroWork::default()).unwrap_err();
        assert!(error.contains("more than 1000 rings"), "{error}");
        let m = parse_macro(&["6,0,0,10,1,1,2,0,0,0"]).unwrap();
        assert_eq!(
            m.instantiate(&[], &mut MacroWork::default()).unwrap().len(),
            2
        );
    }

    #[test]
    fn long_operator_chains_are_refused_not_recursed() {
        let ok = vec!["1"; 257].join("+");
        assert!(parse_expression(&ok).is_ok());
        let long = vec!["1"; 20_000].join("+");
        assert!(parse_expression(&long)
            .err()
            .is_some_and(|e| e.contains("more than 256 operators")));
        let product = vec!["2"; 300].join("x");
        assert!(parse_expression(&product).is_err());
    }

    #[test]
    fn expressions_follow_the_usual_precedence() {
        let e = parse_expression("$1x2+-$2/(1+1)").expect("parses");
        let vars = HashMap::from([(1, 3.0), (2, 4.0)]);
        assert_eq!(e.value(&vars), 4.0);
        assert_eq!(parse_expression("$9").expect("parses").value(&vars), 0.0);
        assert!(parse_expression("(1").is_err());
        let deep = format!("{}1{}", "(".repeat(100), ")".repeat(100));
        assert!(parse_expression(&deep).is_err());
        let minus = format!("{}1", "-".repeat(100));
        assert!(parse_expression(&minus).is_err());
    }

    #[test]
    fn altiums_rounded_rectangle_macro() {
        // Two crossed rectangles and four corner circles, as Altium writes a rounded pad.
        let m = parse_macro(&[
            "21,1,1.50000,0.45000,0,0,0.0",
            "21,1,1.35000,0.60000,0,0,0.0",
            "1,1,0.15000,0.67500,-0.22500",
            "1,1,0.15000,-0.67500,-0.22500",
            "1,1,0.15000,-0.67500,0.22500",
            "1,1,0.15000,0.67500,0.22500",
        ])
        .expect("parses");
        let areas = m
            .instantiate(&[], &mut MacroWork::default())
            .expect("makes");
        assert_eq!(areas.len(), 6);
    }

    #[test]
    fn exposure_off_cuts_a_hole() {
        let m = parse_macro(&["21,1,10,10,0,0,0", "1,0,5,0,0"]).expect("parses");
        let areas = m
            .instantiate(&[], &mut MacroWork::default())
            .expect("makes");
        let expected = 100.0 - std::f64::consts::PI * 6.25;
        assert!(
            (area_of(&areas) - expected).abs() < 0.01,
            "{}",
            area_of(&areas)
        );
    }

    #[test]
    fn variables_from_the_ad_command_and_defined_ones() {
        let m = parse_macro(&["1,1,$1,$2,$3", "$5=$4x0.25", "1,0,$5,$2,$3"]).expect("parses");
        let areas = m
            .instantiate(&[2.0, 0.0, 0.0, 4.0], &mut MacroWork::default())
            .expect("makes");
        let expected = std::f64::consts::PI * (1.0 - 0.25);
        assert!((area_of(&areas) - expected).abs() < 0.01);
        let twice = parse_macro(&["$1=2"]).expect("parses");
        assert!(twice
            .instantiate(&[1.0], &mut MacroWork::default())
            .is_err());
    }

    #[test]
    fn a_thermal_is_a_ring_less_four_gaps() {
        let pieces = thermal(pt(0.0, 0.0), 2.524, 2.016, 0.254).expect("valid");
        assert_eq!(pieces.len(), 4);
        let ring = std::f64::consts::PI * (1.262f64.powi(2) - 1.008f64.powi(2));
        // Each gap takes about its width times the ring's width, twice per axis.
        let gaps = 4.0 * 0.254 * (1.262 - 1.008);
        let got = area_of(&pieces);
        assert!((got - (ring - gaps)).abs() < 0.01, "{got} {}", ring - gaps);
        // The piece in the first quadrant stays there.
        let b = pieces[0].bounds().expect("has bounds");
        assert!(b.max.x > 1.0 && b.max.y > 1.0);
    }

    #[test]
    fn standard_apertures() {
        let o = standard("O", &[2.2, 1.7]).expect("valid");
        let a = area_of(&o.areas().expect("areas"));
        let expected = 0.5 * 1.7 + std::f64::consts::PI * 0.85f64.powi(2);
        assert!((a - expected).abs() < 1e-2, "{a}");
        let c = standard("C", &[1.0, 0.5]).expect("valid");
        let a = area_of(&c.areas().expect("areas"));
        assert!((a - std::f64::consts::PI * (0.25 - 0.0625)).abs() < 1e-2);
        assert!(standard("C", &[0.0]).expect("zero is fine").areas() == Some(Vec::new()));
        assert!(standard("R", &[0.0, 1.0]).is_err());
        assert!(standard("P", &[1.0, 13.0]).is_err());
    }
}
