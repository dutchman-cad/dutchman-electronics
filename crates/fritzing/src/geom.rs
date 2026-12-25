//! Matrices, lengths, and the path language of SVG 1.1, all with limits.
//!
//! The rules are those of the W3C Recommendation "Scalable Vector Graphics (SVG) 1.1 (Second
//! Edition)", cited by section number (docs/fritzing/sources.md).

use board_model::Point;

/// Straight pieces that stand for one Bezier curve.
const CURVE_STEPS: u32 = 24;
/// Straight pieces that stand for a whole turn of an arc.
const TURN_STEPS: f64 = 96.0;
/// Numbers beyond this are not from a real drawing.
const MAX_NUMBER: f64 = 1e9;
/// The most steps for finding which pieces of all the paths lie inside which.
const MAX_WORK: usize = 400_000_000;
/// The most transforms in one attribute.
const MAX_TRANSFORMS: usize = 1_000;

/// The matrix of SVG 1.1, 7.4: x' = a·x + c·y + e, and y' = b·x + d·y + f.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Matrix {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
}

impl Matrix {
    pub const IDENTITY: Self = Self {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };

    pub const fn shift(x: f64, y: f64) -> Self {
        Self {
            e: x,
            f: y,
            ..Self::IDENTITY
        }
    }

    pub const fn scale(x: f64, y: f64) -> Self {
        Self {
            a: x,
            d: y,
            ..Self::IDENTITY
        }
    }

    fn turn(deg: f64) -> Self {
        let (sin, cos) = deg.to_radians().sin_cos();
        Self {
            a: cos,
            b: sin,
            c: -sin,
            d: cos,
            e: 0.0,
            f: 0.0,
        }
    }

    /// This matrix after `first`: a point goes through `first`, then through this one.
    pub fn after(&self, first: &Self) -> Self {
        let origin = self.apply(Point {
            x: first.e,
            y: first.f,
        });
        Self {
            a: self.a * first.a + self.c * first.b,
            b: self.b * first.a + self.d * first.b,
            c: self.a * first.c + self.c * first.d,
            d: self.b * first.c + self.d * first.d,
            e: origin.x,
            f: origin.y,
        }
    }

    pub fn apply(&self, p: Point) -> Point {
        Point {
            x: self.a * p.x + self.c * p.y + self.e,
            y: self.b * p.x + self.d * p.y + self.f,
        }
    }

    pub fn determinant(&self) -> f64 {
        self.a * self.d - self.b * self.c
    }

    /// The scale, when the matrix turns, mirrors, and scales alike in both directions, so that a
    /// circle stays a circle and a line keeps one width.
    pub fn even_scale(&self) -> Option<f64> {
        let x = self.a.hypot(self.b);
        let y = self.c.hypot(self.d);
        let across = self.a * self.c + self.b * self.d;
        let even = x > 0.0 && (x - y).abs() <= 1e-3 * x && across.abs() <= 1e-3 * x * y;
        even.then_some((x + y) / 2.0)
    }

    pub fn is_usable(&self) -> bool {
        [self.a, self.b, self.c, self.d, self.e, self.f]
            .iter()
            .all(|v| v.is_finite() && v.abs() <= MAX_NUMBER)
            && self.determinant().abs() > 1e-18
    }
}

/// How much may still be made of a sketch: points of drawings and pieces of copper. One budget
/// holds for a whole sketch, so a small file can't grow without end.
#[derive(Debug)]
pub(crate) struct Budget {
    left: usize,
    /// Steps left for finding which pieces of a path lie inside which.
    work: usize,
    spent: bool,
}

impl Budget {
    pub const fn new(left: usize) -> Self {
        Self {
            left,
            work: MAX_WORK,
            spent: false,
        }
    }

    /// Takes `n` points, or says that there are none left.
    pub fn take(&mut self, n: usize) -> bool {
        match self.left.checked_sub(n) {
            Some(left) if !self.spent => self.left = left,
            _ => self.spent = true,
        }
        !self.spent
    }

    fn work(&mut self, n: usize) -> bool {
        let left = self.work.checked_sub(n);
        self.work = left.unwrap_or(self.work);
        left.is_some()
    }

    /// Whether more was asked for than there was.
    pub const fn is_spent(&self) -> bool {
        self.spent
    }
}

/// One piece of a path: a chain of points.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Chain {
    pub points: Vec<Point>,
    pub closed: bool,
    /// Part of it was a curve, now made of short straight pieces.
    pub curved: bool,
}

/// Reads numbers one after the other (SVG 1.1, 8.3.9): they may be apart by white space or one
/// comma, and may touch where the next one starts with a sign or a second decimal point.
pub(crate) struct Scanner<'a> {
    rest: &'a str,
}

impl<'a> Scanner<'a> {
    pub const fn new(text: &'a str) -> Self {
        Self { rest: text }
    }

    fn skip(&mut self) {
        self.rest = self.rest.trim_start();
        if let Some(rest) = self.rest.strip_prefix(',') {
            self.rest = rest.trim_start();
        }
    }

    pub fn at_end(&mut self) -> bool {
        self.skip();
        self.rest.is_empty()
    }

    /// The next letter, when a letter is next.
    fn letter(&mut self) -> Option<char> {
        self.rest = self.rest.trim_start();
        let c = self.rest.chars().next().filter(char::is_ascii_alphabetic)?;
        self.rest = self.rest.get(1..)?;
        Some(c)
    }

    fn number_is_next(&mut self) -> bool {
        self.skip();
        self.rest
            .starts_with(|c: char| c.is_ascii_digit() || matches!(c, '+' | '-' | '.'))
    }

    pub fn number(&mut self) -> Option<f64> {
        self.skip();
        let bytes = self.rest.as_bytes();
        let digits = |mut at: usize| {
            while bytes.get(at).is_some_and(u8::is_ascii_digit) {
                at = at.saturating_add(1);
            }
            at
        };
        let sign = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));
        let mut end = digits(sign);
        if bytes.get(end) == Some(&b'.') {
            end = digits(end.saturating_add(1));
        }
        if matches!(bytes.get(end), Some(b'e' | b'E')) {
            let mut from = end.saturating_add(1);
            if matches!(bytes.get(from), Some(b'+' | b'-')) {
                from = from.saturating_add(1);
            }
            let to = digits(from);
            // Without digits the "e" starts a unit, such as "em".
            if to > from {
                end = to;
            }
        }
        let value: f64 = self.rest.get(..end)?.parse().ok()?;
        self.rest = self.rest.get(end..)?;
        (value.is_finite() && value.abs() <= MAX_NUMBER).then_some(value)
    }

    /// A flag of an arc is one digit, and the next number may touch it (SVG 1.1, 8.3.9).
    fn flag(&mut self) -> Option<bool> {
        self.skip();
        let flag = match self.rest.chars().next()? {
            '0' => false,
            '1' => true,
            _ => return None,
        };
        self.rest = self.rest.get(1..)?;
        Some(flag)
    }

    fn pair(&mut self) -> Option<Point> {
        Some(Point {
            x: self.number()?,
            y: self.number()?,
        })
    }

    pub fn rest(&self) -> &'a str {
        self.rest.trim()
    }
}

/// One number and nothing else.
pub(crate) fn number(text: &str) -> Option<f64> {
    let (value, unit) = length(text)?;
    unit.is_empty().then_some(value)
}

/// A number and the unit behind it (SVG 1.1, 7.10).
pub(crate) fn length(text: &str) -> Option<(f64, &str)> {
    let mut scanner = Scanner::new(text);
    let value = scanner.number()?;
    Some((value, scanner.rest()))
}

/// The list in a `transform` attribute (SVG 1.1, 7.6): the last one applies first.
pub(crate) fn transforms(text: &str) -> Option<Matrix> {
    let mut all = Matrix::IDENTITY;
    let mut rest = text.trim();
    let mut count = 0_usize;
    while !rest.is_empty() {
        count = count.saturating_add(1);
        if count > MAX_TRANSFORMS {
            return None;
        }
        let (name, after) = rest.split_once('(')?;
        let (values, after) = after.split_once(')')?;
        rest = after.trim_start_matches(|c: char| c == ',' || c.is_whitespace());
        let mut scanner = Scanner::new(values);
        let mut v = Vec::new();
        while !scanner.at_end() {
            if v.len() >= 6 {
                return None;
            }
            v.push(scanner.number()?);
        }
        let one = match (name.trim(), v.as_slice()) {
            ("matrix", &[a, b, c, d, e, f]) => Matrix { a, b, c, d, e, f },
            ("translate", &[x]) => Matrix::shift(x, 0.0),
            ("translate", &[x, y]) => Matrix::shift(x, y),
            ("scale", &[s]) => Matrix::scale(s, s),
            ("scale", &[x, y]) => Matrix::scale(x, y),
            ("rotate", &[deg]) => Matrix::turn(deg),
            ("rotate", &[deg, x, y]) => Matrix::shift(x, y)
                .after(&Matrix::turn(deg))
                .after(&Matrix::shift(-x, -y)),
            ("skewX", &[deg]) => Matrix {
                c: deg.to_radians().tan(),
                ..Matrix::IDENTITY
            },
            ("skewY", &[deg]) => Matrix {
                b: deg.to_radians().tan(),
                ..Matrix::IDENTITY
            },
            _ => return None,
        };
        all = all.after(&one);
        if !all.is_usable() {
            return None;
        }
    }
    Some(all)
}

/// The points of a `points` attribute (SVG 1.1, 9.7).
pub(crate) fn points(text: &str, budget: &mut Budget) -> Option<Vec<Point>> {
    let mut scanner = Scanner::new(text);
    let mut out = Vec::new();
    while !scanner.at_end() {
        if !budget.take(1) {
            return None;
        }
        out.push(scanner.pair()?);
    }
    Some(out)
}

struct PathReader<'b> {
    budget: &'b mut Budget,
    done: Vec<Chain>,
    open: Chain,
    /// The point we are at, and where the open piece started.
    at: Point,
    start: Point,
}

impl PathReader<'_> {
    fn add(&mut self, p: Point) -> Option<()> {
        if !p.x.is_finite() || !p.y.is_finite() || !self.budget.take(1) {
            return None;
        }
        if self.open.points.is_empty() {
            self.open.points.push(self.at);
        }
        self.open.points.push(p);
        self.at = p;
        Some(())
    }

    fn finish(&mut self) {
        let piece = std::mem::take(&mut self.open);
        if piece.points.len() > 1 {
            self.done.push(piece);
        }
    }

    fn curve(&mut self, from: Point, c1: Point, c2: Point, to: Point) -> Option<()> {
        for step in 1..=CURVE_STEPS {
            let t = f64::from(step) / f64::from(CURVE_STEPS);
            let u = 1.0 - t;
            let (w0, w1, w2, w3) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            let p = if step == CURVE_STEPS {
                to
            } else {
                Point {
                    x: w0 * from.x + w1 * c1.x + w2 * c2.x + w3 * to.x,
                    y: w0 * from.y + w1 * c1.y + w2 * c2.y + w3 * to.y,
                }
            };
            self.add(p)?;
        }
        self.open.curved = true;
        Some(())
    }

    /// An arc of an ellipse, with the center found as SVG 1.1, F.6.5 and F.6.6 say.
    fn arc(
        &mut self,
        rx: f64,
        ry: f64,
        deg: f64,
        large: bool,
        sweep: bool,
        to: Point,
    ) -> Option<()> {
        let from = self.at;
        let (mut rx, mut ry) = (rx.abs(), ry.abs());
        if from == to {
            return Some(());
        }
        if rx == 0.0 || ry == 0.0 {
            return self.add(to);
        }
        let (sin, cos) = deg.to_radians().sin_cos();
        let (dx, dy) = ((from.x - to.x) / 2.0, (from.y - to.y) / 2.0);
        let (px, py) = (cos * dx + sin * dy, cos * dy - sin * dx);
        let reach = (px / rx).powi(2) + (py / ry).powi(2);
        if reach > 1.0 {
            rx *= reach.sqrt();
            ry *= reach.sqrt();
        }
        let below = (rx * py).powi(2) + (ry * px).powi(2);
        let above = ((rx * ry).powi(2) - below).max(0.0);
        let mut k = (above / below).sqrt();
        if large == sweep {
            k = -k;
        }
        let (qx, qy) = (k * rx * py / ry, -k * ry * px / rx);
        let start = ((py - qy) / ry).atan2((px - qx) / rx);
        let end = ((-py - qy) / ry).atan2((-px - qx) / rx);
        let turn = std::f64::consts::TAU;
        let mut span = (end - start).rem_euclid(turn);
        if !sweep {
            span -= turn;
        }
        let center = Point {
            x: cos * qx - sin * qy + (from.x + to.x) / 2.0,
            y: sin * qx + cos * qy + (from.y + to.y) / 2.0,
        };
        let wanted = (span.abs() / turn * TURN_STEPS).ceil();
        if !wanted.is_finite() {
            return None;
        }
        let mut step = 1.0;
        while step < wanted {
            let (s, c) = (start + span * step / wanted).sin_cos();
            let (x, y) = (rx * c, ry * s);
            self.add(Point {
                x: center.x + cos * x - sin * y,
                y: center.y + sin * x + cos * y,
            })?;
            step += 1.0;
        }
        self.add(to)?;
        self.open.curved = true;
        Some(())
    }
}

/// The pieces of a path (SVG 1.1, 8.3). `None` when it can't be read whole.
pub(crate) fn path(text: &str, budget: &mut Budget) -> Option<Vec<Chain>> {
    let origin = Point::default();
    let mut scanner = Scanner::new(text);
    let mut r = PathReader {
        budget,
        done: Vec::new(),
        open: Chain::default(),
        at: origin,
        start: origin,
    };
    // The last control point, for the short forms S and T, and which kind of curve it was of.
    let mut control: Option<(char, Point)> = None;
    let mut first = true;
    while !scanner.at_end() {
        let letter = scanner.letter()?;
        let kind = letter.to_ascii_uppercase();
        if first && kind != 'M' {
            return None;
        }
        first = false;
        let relative = letter.is_ascii_lowercase();
        if kind == 'Z' {
            r.open.closed = true;
            r.finish();
            r.at = r.start;
            control = None;
            continue;
        }
        let mut again = false;
        // A command may repeat without its letter (SVG 1.1, 8.3.1).
        while !again || scanner.number_is_next() {
            let base = if relative { r.at } else { origin };
            let place = |p: Point| Point {
                x: base.x + p.x,
                y: base.y + p.y,
            };
            // The last control point, seen from the other side of the point we are at.
            let mirrored = |of: char, at: Point| match control {
                Some((kind, c)) if kind == of => Point {
                    x: 2.0 * at.x - c.x,
                    y: 2.0 * at.y - c.y,
                },
                _ => at,
            };
            let from = r.at;
            let mut next = None;
            match kind {
                'M' if !again => {
                    let p = place(scanner.pair()?);
                    // An open piece is kept as it is, without an edge back to its start.
                    r.finish();
                    if !r.budget.take(1) {
                        return None;
                    }
                    r.at = p;
                    r.start = p;
                }
                // More pairs after the first one of a "move to" are lines (SVG 1.1, 8.3.2).
                'M' | 'L' => {
                    let p = place(scanner.pair()?);
                    r.add(p)?;
                }
                'H' => {
                    let x = base.x + scanner.number()?;
                    r.add(Point { x, y: from.y })?;
                }
                'V' => {
                    let y = base.y + scanner.number()?;
                    r.add(Point { x: from.x, y })?;
                }
                'C' | 'S' => {
                    let c1 = if kind == 'C' {
                        place(scanner.pair()?)
                    } else {
                        mirrored('C', from)
                    };
                    let c2 = place(scanner.pair()?);
                    let to = place(scanner.pair()?);
                    r.curve(from, c1, c2, to)?;
                    next = Some(('C', c2));
                }
                'Q' | 'T' => {
                    let q = if kind == 'Q' {
                        place(scanner.pair()?)
                    } else {
                        mirrored('Q', from)
                    };
                    let to = place(scanner.pair()?);
                    let toward = |end: Point| Point {
                        x: end.x + (q.x - end.x) * 2.0 / 3.0,
                        y: end.y + (q.y - end.y) * 2.0 / 3.0,
                    };
                    r.curve(from, toward(from), toward(to), to)?;
                    next = Some(('Q', q));
                }
                'A' => {
                    let radii = scanner.pair()?;
                    let deg = scanner.number()?;
                    let large = scanner.flag()?;
                    let sweep = scanner.flag()?;
                    let to = place(scanner.pair()?);
                    r.arc(radii.x, radii.y, deg, large, sweep, to)?;
                }
                _ => return None,
            }
            control = next;
            again = true;
        }
    }
    r.finish();
    Some(r.done)
}

/// Twice the area inside a closed chain of points, positive when it runs counter-clockwise in
/// axes whose Y points up.
pub(crate) fn doubled_area(points: &[Point]) -> f64 {
    let next = points.iter().cycle().skip(1);
    points
        .iter()
        .zip(next)
        .map(|(p, q)| p.x * q.y - q.x * p.y)
        .sum()
}

/// Whether a point is inside a closed chain of points.
pub(crate) fn contains(points: &[Point], p: Point) -> bool {
    let next = points.iter().cycle().skip(1);
    points.iter().zip(next).fold(false, |inside, (a, b)| {
        let crosses =
            (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x;
        inside != crosses
    })
}

/// A filled area and the holes in it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Area {
    pub outer: Vec<Point>,
    pub holes: Vec<Vec<Point>>,
}

/// The areas that the pieces of one path fill (SVG 1.1, 11.3). A piece inside an odd number of
/// others is a hole. `None` when the direction of the pieces says otherwise under the "nonzero"
/// rule, or when there are too many pieces to tell. The pieces must not cross each other.
pub(crate) fn areas(pieces: &[Chain], even_odd: bool, budget: &mut Budget) -> Option<Vec<Area>> {
    // A piece is filled as if it were closed (SVG 1.1, 11.3). Pieces without an area fill nothing.
    let pieces: Vec<(&[Point], f64)> = pieces
        .iter()
        .map(|piece| (piece.points.as_slice(), doubled_area(&piece.points)))
        .filter(|(points, area)| points.len() >= 3 && *area != 0.0)
        .collect();
    let total = pieces
        .iter()
        .fold(0_usize, |n, (points, _)| n.saturating_add(points.len()));
    if !budget.work(pieces.len().saturating_mul(total)) {
        return None;
    }
    let mut out: Vec<(usize, Area)> = Vec::new();
    let mut holes = Vec::new();
    for (i, (points, area)) in pieces.iter().enumerate() {
        let first = *points.first()?;
        let around: Vec<(usize, f64)> = pieces
            .iter()
            .enumerate()
            .filter(|(j, (other, _))| *j != i && contains(other, first))
            .map(|(j, (_, area))| (j, *area))
            .collect();
        let is_hole = around.len() % 2 == 1;
        let turns = around.iter().map(|(_, a)| a.signum()).sum::<f64>() + area.signum();
        if !even_odd && (turns == 0.0) != is_hole {
            return None;
        }
        if is_hole {
            // The smallest piece around a hole is the edge of the area that it is in.
            let edge = around
                .iter()
                .min_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))?
                .0;
            holes.push((edge, points.to_vec()));
        } else {
            let outer = points.to_vec();
            out.push((
                i,
                Area {
                    outer,
                    holes: Vec::new(),
                },
            ));
        }
    }
    for (edge, hole) in holes {
        // `out` is in rising order of its first field.
        let at = out.binary_search_by_key(&edge, |(i, _)| *i).ok()?;
        out.get_mut(at)?.1.holes.push(hole);
    }
    Some(out.into_iter().map(|(_, area)| area).collect())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]
    use super::*;

    fn pt(x: f64, y: f64) -> Point {
        Point { x, y }
    }

    fn read(text: &str) -> Vec<Chain> {
        path(text, &mut Budget::new(10_000)).unwrap()
    }

    #[test]
    fn numbers_may_touch() {
        let mut s = Scanner::new("1.5.25-3e1,+4");
        let all: Vec<f64> = std::iter::from_fn(|| s.number()).collect();
        assert_eq!(all, [1.5, 0.25, -30.0, 4.0]);
        assert_eq!(length("0.5in"), Some((0.5, "in")));
        assert_eq!(length("2em"), Some((2.0, "em")));
        assert_eq!(number("2 3"), None);
        assert_eq!(number("nan"), None);
    }

    #[test]
    fn transforms_apply_from_the_right() {
        let m = transforms("translate(10, 0) scale(2)").unwrap();
        assert_eq!(m.apply(pt(1.0, 1.0)), pt(12.0, 2.0));
        let m = transforms("rotate(90 1 1)").unwrap();
        let p = m.apply(pt(2.0, 1.0));
        assert!((p.x - 1.0).abs() < 1e-9 && (p.y - 2.0).abs() < 1e-9);
        assert_eq!(transforms("matrix(1 0 0 1 0)"), None);
        assert_eq!(transforms("scale(0)"), None);
        assert_eq!(transforms("spin(4)"), None);
    }

    #[test]
    fn relative_and_repeated_commands_are_read() {
        let pieces = read("m1 1 2 0 0 2h-2zM5 5L6 5");
        assert_eq!(pieces.len(), 2);
        assert!(pieces[0].closed && !pieces[1].closed);
        assert_eq!(
            pieces[0].points,
            [pt(1.0, 1.0), pt(3.0, 1.0), pt(3.0, 3.0), pt(1.0, 3.0)]
        );
    }

    #[test]
    fn a_path_after_a_close_starts_where_the_last_one_did() {
        let pieces = read("M1 1h4v4zl1 0");
        assert_eq!(pieces[1].points, [pt(1.0, 1.0), pt(2.0, 1.0)]);
    }

    #[test]
    fn arcs_run_the_way_the_flags_say() {
        // With sweep on, the arc from (1,0) to (-1,0) about (0,0) runs through (0,1).
        let pieces = read("M1 0A1 1 0 01-1 0");
        let middle = pieces[0].points[pieces[0].points.len() / 2];
        assert!(middle.x.abs() < 1e-6 && (middle.y - 1.0).abs() < 1e-6);
        assert!(pieces[0].curved);
    }

    #[test]
    fn curves_end_on_their_end_point() {
        let pieces = read("M0 0C0 1 1 1 1 0S2-1 2 0Q3 1 4 0T6 0");
        assert_eq!(pieces[0].points.last(), Some(&pt(6.0, 0.0)));
        assert_eq!(pieces[0].points.len(), 97);
    }

    #[test]
    fn broken_paths_are_refused() {
        for text in ["L1 1", "M1", "M1 1X2", "M1 1A1 1 0 2 0 3 3", "M1 1 e"] {
            assert_eq!(path(text, &mut Budget::new(100)), None, "{text}");
        }
        assert_eq!(path("M0 0H1H2H3H4", &mut Budget::new(3)), None);
    }

    #[test]
    fn pieces_that_turn_the_other_way_are_holes() {
        let pieces = read("M0 0H10V10H0zM2 2V4H4V2z");
        let found = areas(&pieces, false, &mut Budget::new(0)).unwrap();
        assert_eq!((found.len(), found[0].holes.len()), (1, 1));
        // The same direction fills the inner piece too, which we don't describe.
        let same = read("M0 0H10V10H0zM2 2H4V4H2z");
        assert_eq!(areas(&same, false, &mut Budget::new(0)), None);
        assert_eq!(
            areas(&same, true, &mut Budget::new(0)).unwrap()[0]
                .holes
                .len(),
            1
        );
    }

    #[test]
    fn an_island_in_a_hole_is_an_area_of_its_own() {
        let pieces = read("M0 0H10V10H0zM2 2V8H8V2zM4 4H6V6H4z");
        let found = areas(&pieces, false, &mut Budget::new(0)).unwrap();
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].holes.len(), 1);
        assert!(found[1].holes.is_empty());
    }
}
