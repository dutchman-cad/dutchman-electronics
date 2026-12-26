//! Drawings: the shapes of an SVG file with their paint and place.
//!
//! The rules are those of the W3C Recommendation "Scalable Vector Graphics (SVG) 1.1 (Second
//! Edition)", cited by section number (docs/fritzing/sources.md). Only what the drawings of
//! sketches use is read. Any other shape is kept with the reason why it can't be read, so that a
//! note can count it.

use std::rc::Rc;

use board_model::{HorizontalAnchor, Point};

use crate::geom::{self, Budget, Chain, Matrix};
use crate::xml::{Node, Tree};

/// The most elements in one drawing.
const MAX_ELEMENTS: usize = 200_000;
/// Units of the board view in one inch (docs/fritzing/plan.md, "Units").
pub(crate) const UNITS_PER_INCH: f64 = 90.0;
/// How far the two scales of a drawing may differ, as a part of the scale. The sizes in files
/// are rounded to about six digits.
const EVEN_WITHIN: f64 = 1e-3;

/// An element with an `id`, and the one around it.
#[derive(Debug)]
struct Group {
    id: String,
    around: Option<Rc<Group>>,
}

#[derive(Clone, Debug)]
pub(crate) enum Geometry {
    Circle {
        center: Point,
        radius: f64,
    },
    /// `round` is the radius of the corners: 0 for sharp ones.
    Rect {
        corner: Point,
        width: f64,
        height: f64,
        round: f64,
    },
    Path(Vec<Chain>),
}

/// A drawn shape. Its geometry is in its own axes, and `matrix` leads to the drawing's: units of
/// the board view, from the upper left corner, with Y down.
#[derive(Clone, Debug)]
pub(crate) struct Shape {
    pub geometry: Geometry,
    pub matrix: Matrix,
    pub filled: bool,
    /// The width of the drawn line in the shape's own axes, when it has a line.
    pub line: Option<f64>,
    pub even_odd: bool,
    /// Why the shape can't be read, when it can't.
    pub flaw: Option<&'static str>,
    inside: Option<Rc<Group>>,
}

impl Shape {
    /// The ids of the shape and of the groups around it, from the inside out.
    pub fn ids(&self) -> impl Iterator<Item = &str> {
        ids(self.inside.as_deref())
    }

    /// Whether it shows anything, or may do so: a shape with a flaw may.
    pub fn is_drawn(&self) -> bool {
        self.filled || self.line.is_some() || self.flaw.is_some()
    }

    /// Whether its edges have curves, which become short straight pieces in [`Self::chains`].
    pub fn is_curved(&self) -> bool {
        match &self.geometry {
            Geometry::Circle { .. } => true,
            Geometry::Rect { round, .. } => *round > 0.0,
            Geometry::Path(pieces) => pieces.iter().any(|piece| piece.curved),
        }
    }

    /// The edges of the shape as chains of points, in its own axes.
    pub fn chains(&self, budget: &mut Budget) -> Option<Vec<Chain>> {
        let path = match &self.geometry {
            // Each part of a kind gets a copy of the drawing, so the copies count too.
            Geometry::Path(pieces) => {
                let points = pieces
                    .iter()
                    .fold(1_usize, |n, piece| n.saturating_add(piece.points.len()));
                return budget.take(points).then(|| pieces.clone());
            }
            Geometry::Circle { center, radius } => {
                let (left, right) = (center.x - radius, center.x + radius);
                let y = center.y;
                format!(
                    "M{left} {y}A{radius} {radius} 0 0 1 {right} {y}\
                     A{radius} {radius} 0 0 1 {left} {y}z"
                )
            }
            Geometry::Rect {
                corner,
                width,
                height,
                round,
            } => {
                let (x, y) = (corner.x, corner.y);
                if *round > 0.0 {
                    let (w, h) = (width - 2.0 * round, height - 2.0 * round);
                    let arc = |x: f64, y: f64| format!("a{round} {round} 0 0 1 {x} {y}");
                    format!(
                        "M{} {y}h{w}{}v{h}{}h{}{}v{}{}z",
                        x + round,
                        arc(*round, *round),
                        arc(-round, *round),
                        -w,
                        arc(-round, -round),
                        -h,
                        arc(*round, -round),
                    )
                } else {
                    format!("M{x} {y}h{width}v{height}h{}z", -width)
                }
            }
        };
        geom::path(&path, budget)
    }
}

fn ids(from: Option<&Group>) -> impl Iterator<Item = &str> {
    std::iter::successors(from, |group| group.around.as_deref()).map(|group| group.id.as_str())
}

/// A text of one line, at a point of its own axes.
#[derive(Clone, Debug)]
pub(crate) struct Label {
    pub content: String,
    pub at: Point,
    /// The font size, in the text's own axes.
    pub size: f64,
    pub anchor: HorizontalAnchor,
    pub matrix: Matrix,
    pub flaw: Option<&'static str>,
    inside: Option<Rc<Group>>,
}

impl Label {
    /// The ids of the text and of the groups around it, from the inside out.
    pub fn ids(&self) -> impl Iterator<Item = &str> {
        ids(self.inside.as_deref())
    }
}

#[derive(Debug, Default)]
pub(crate) struct Picture {
    /// The width in units of the board view.
    pub width: f64,
    pub shapes: Vec<Shape>,
    pub labels: Vec<Label>,
}

/// What an element takes over from the elements around it (SVG 1.1, 6.2 and 11.2 to 11.4).
#[derive(Clone)]
struct State {
    matrix: Matrix,
    filled: bool,
    stroked: bool,
    line_width: Option<f64>,
    even_odd: bool,
    hidden: bool,
    font_size: Option<f64>,
    anchor: HorizontalAnchor,
    flaw: Option<&'static str>,
    inside: Option<Rc<Group>>,
}

const STYLED: &str = "a style sheet sets its paint";
const NO_SIZE: &str = "the drawing's size has no unit that we know";

impl Picture {
    /// Reads a drawing. The error says in a few words why it can't be read.
    pub fn parse(bytes: &[u8], budget: &mut Budget) -> Result<Self, &'static str> {
        let tree =
            Tree::parse(bytes, MAX_ELEMENTS).map_err(|_| "the drawing is not readable XML")?;
        if !budget.take(tree.count()) {
            return Err("the sketch holds too much detail");
        }
        let root = tree
            .root()
            .filter(|root| root.name == "svg")
            .ok_or("the drawing is not SVG")?;
        let (matrix, width) = base(root).ok_or(NO_SIZE)?;
        let mut reader = Reading {
            has_css: tree.named("style").next().is_some(),
            tree: &tree,
            budget,
            picture: Self {
                width,
                ..Self::default()
            },
        };
        // A rule for more than a class may paint any shape, so none of them is sure. The same
        // holds for a sheet that is too long to be kept whole.
        let is_plain = tree
            .named("style")
            .all(|sheet| !sheet.is_cut && only_classes(&sheet.text));
        let start = State {
            matrix,
            filled: true,
            stroked: false,
            line_width: Some(1.0),
            even_odd: false,
            hidden: false,
            font_size: None,
            anchor: HorizontalAnchor::Left,
            flaw: (!is_plain).then_some(STYLED),
            inside: None,
        };
        reader.element(root, &start, true);
        Ok(reader.picture)
    }
}

/// Whether each rule of a style sheet is for one class of elements (`.a, .b { ... }`; CSS 2.1,
/// 5.2.1 and 5.8.3).
fn only_classes(sheet: &str) -> bool {
    let mut plain = String::new();
    let mut rest = sheet;
    while let Some((before, after)) = rest.split_once("/*") {
        plain.push_str(before);
        rest = after.split_once("*/").map_or("", |(_, rest)| rest);
    }
    plain.push_str(rest);
    plain
        .split('}')
        .filter_map(|rule| rule.split_once('{'))
        .flat_map(|(names, _)| names.split(','))
        .map(str::trim)
        // Rules such as `@font-face` select no element.
        .filter(|name| !name.starts_with('@'))
        .all(|name| {
            name.strip_prefix('.').is_some_and(|class| {
                !class.is_empty()
                    && class
                        .chars()
                        .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-'))
            })
        })
}

/// A length with a unit, in units of the board view (SVG 1.1, 7.10; CSS 2.1, 4.3.2).
fn physical(text: Option<&str>) -> Option<f64> {
    let (value, unit) = geom::length(text?)?;
    let inches = match unit {
        "in" => value,
        "mm" => value / 25.4,
        "cm" => value / 2.54,
        "pt" => value / 72.0,
        _ => return None,
    };
    (inches > 0.0 && inches < 1_000.0).then_some(inches * UNITS_PER_INCH)
}

/// The matrix from the drawing's own axes to units of the board view, and the drawing's width
/// in those (SVG 1.1, 7.7 and 7.8).
fn base(root: &Node) -> Option<(Matrix, f64)> {
    let width = physical(root.attribute("width"))?;
    let height = physical(root.attribute("height"))?;
    let mut scanner = geom::Scanner::new(root.attribute("viewBox")?);
    let x = scanner.number()?;
    let y = scanner.number()?;
    let across = scanner.number()?;
    let down = scanner.number()?;
    if across <= 0.0 || down <= 0.0 || !scanner.at_end() {
        return None;
    }
    let (sx, sy) = (width / across, height / down);
    let scale = sx.min(sy);
    let even = (sx - sy).abs() <= EVEN_WITHIN * scale;
    let fit = root.attribute("preserveAspectRatio").map(str::trim);
    if !even && !matches!(fit, None | Some("xMidYMid" | "xMidYMid meet")) {
        return None;
    }
    // The default, "xMidYMid meet", keeps the drawing in the middle.
    let matrix = Matrix::shift(
        (width - across * scale) / 2.0,
        (height - down * scale) / 2.0,
    )
    .after(&Matrix::scale(scale, scale))
    .after(&Matrix::shift(-x, -y));
    matrix.is_usable().then_some((matrix, width))
}

struct Reading<'t, 'b> {
    tree: &'t Tree,
    budget: &'b mut Budget,
    has_css: bool,
    picture: Picture,
}

/// The value of a property: from the `style` attribute, which goes first, or from the attribute
/// of that name (SVG 1.1, 6.4).
fn property<'n>(node: &'n Node, name: &str) -> Option<&'n str> {
    let in_style = node.attribute("style").and_then(|style| {
        style
            .split(';')
            .filter_map(|one| one.split_once(':'))
            .filter(|(key, _)| key.trim() == name)
            .map(|(_, value)| value)
            .next_back()
    });
    in_style
        .or_else(|| node.attribute(name))
        .map(|value| value.trim_end_matches("!important").trim())
        .filter(|value| !value.is_empty() && *value != "inherit")
}

/// A number in the axes of the drawing, without a unit or in `px`, which are the same (SVG 1.1,
/// 7.10).
fn user(text: &str) -> Option<f64> {
    let (value, unit) = geom::length(text)?;
    matches!(unit, "" | "px").then_some(value)
}

/// A coordinate or size of a shape: 0 when it is not given.
fn coordinate(node: &Node, name: &str) -> Option<f64> {
    node.attribute(name).map_or(Some(0.0), user)
}

fn paints(value: &str) -> bool {
    !matches!(value, "none" | "transparent")
}

impl State {
    /// The state inside an element.
    fn inside(&self, node: &Node, has_css: bool, is_root: bool) -> Self {
        let mut s = self.clone();
        if let Some(id) = node.attribute("id") {
            s.inside = Some(Rc::new(Group {
                id: id.to_owned(),
                around: s.inside.take(),
            }));
        }
        // An outermost `svg` has no transform in SVG 1.1.
        if let Some(text) = node.attribute("transform").filter(|_| !is_root) {
            match geom::transforms(text).map(|m| s.matrix.after(&m)) {
                Some(matrix) if matrix.is_usable() => s.matrix = matrix,
                _ => s.flaw = Some("its transform is unreadable"),
            }
        }
        if let Some(fill) = property(node, "fill") {
            s.filled = paints(fill);
        }
        if let Some(stroke) = property(node, "stroke") {
            s.stroked = paints(stroke);
        }
        if let Some(width) = property(node, "stroke-width") {
            s.line_width = user(width).filter(|w| *w >= 0.0);
        }
        if let Some(rule) = property(node, "fill-rule") {
            s.even_odd = rule == "evenodd";
        }
        if let Some(size) = property(node, "font-size") {
            s.font_size = user(size).filter(|size| *size > 0.0);
        }
        if let Some(anchor) = property(node, "text-anchor") {
            s.anchor = match anchor {
                "middle" => HorizontalAnchor::Center,
                "end" => HorizontalAnchor::Right,
                _ => HorizontalAnchor::Left,
            };
        }
        if let Some(visibility) = property(node, "visibility") {
            s.hidden = visibility != "visible";
        }
        for name in ["opacity", "fill-opacity", "stroke-opacity"] {
            if property(node, name).and_then(geom::number) == Some(0.0) {
                s.flaw = Some("it is transparent");
            }
        }
        for name in ["clip-path", "mask"] {
            if property(node, name).is_some_and(|value| value != "none") {
                s.flaw = Some("it is clipped");
            }
        }
        if has_css && node.attribute("class").is_some() {
            s.flaw = Some(STYLED);
        }
        s
    }
}

impl Reading<'_, '_> {
    /// Reads an element and what is in it. The XML's depth limit bounds the recursion.
    fn element(&mut self, node: &Node, around: &State, is_root: bool) {
        // A "display" of "none" hides everything inside (SVG 1.1, 11.5).
        if property(node, "display") == Some("none") {
            return;
        }
        let state = around.inside(node, self.has_css, is_root);
        match node.name.as_str() {
            "g" | "a" => self.children(node, &state),
            "svg" if is_root => self.children(node, &state),
            // These draw nothing where they stand (SVG 1.1, 5.3 to 5.5, 6.6, 13, and 14), or are
            // notes of drawing programs.
            "defs" | "symbol" | "clipPath" | "mask" | "pattern" | "linearGradient"
            | "radialGradient" | "marker" | "filter" | "font" | "font-face" | "style"
            | "script" | "title" | "desc" | "metadata" | "namedview" | "perspective" | "cursor"
            | "view" | "color-profile" => {}
            "text" => self.label(node, &state),
            name => self.shape(name, node, &state),
        }
    }

    fn children(&mut self, node: &Node, state: &State) {
        let tree = self.tree;
        for child in node.children.iter().filter_map(|id| tree.node(*id)) {
            self.element(child, state, false);
        }
    }

    fn shape(&mut self, name: &str, node: &Node, state: &State) {
        if state.hidden {
            return;
        }
        let found = self.geometry(name, node);
        let (geometry, mut flaw) = match found {
            Ok(geometry) => (geometry, state.flaw),
            Err(why) => (Geometry::Path(Vec::new()), Some(why)),
        };
        let line = match (state.stroked, state.line_width) {
            (false, _) => None,
            (true, Some(width)) => (width > 0.0).then_some(width),
            (true, None) => {
                flaw = flaw.or(Some("the width of its line is unreadable"));
                None
            }
        };
        self.picture.shapes.push(Shape {
            geometry,
            matrix: state.matrix,
            filled: state.filled,
            line,
            even_odd: state.even_odd,
            flaw,
            inside: state.inside.clone(),
        });
    }

    /// The basic shapes (SVG 1.1, 9) and paths (8).
    fn geometry(&mut self, name: &str, node: &Node) -> Result<Geometry, &'static str> {
        const BROKEN: &str = "its shape is unreadable";
        let at = |name: &str| coordinate(node, name).ok_or(BROKEN);
        let size = |name: &str| at(name).and_then(|v| if v > 0.0 { Ok(v) } else { Err(BROKEN) });
        match name {
            "circle" => Ok(Geometry::Circle {
                center: Point {
                    x: at("cx")?,
                    y: at("cy")?,
                },
                radius: size("r")?,
            }),
            "ellipse" => {
                let center = Point {
                    x: at("cx")?,
                    y: at("cy")?,
                };
                let (rx, ry) = (size("rx")?, size("ry")?);
                if (rx - ry).abs() <= EVEN_WITHIN * rx {
                    return Ok(Geometry::Circle { center, radius: rx });
                }
                let (x, y) = (center.x, center.y);
                let whole = format!(
                    "M{} {y}A{rx} {ry} 0 0 1 {} {y}A{rx} {ry} 0 0 1 {} {y}z",
                    x - rx,
                    x + rx,
                    x - rx
                );
                self.path(&whole)
            }
            "rect" => {
                let corner = Point {
                    x: at("x")?,
                    y: at("y")?,
                };
                let (width, height) = (size("width")?, size("height")?);
                // One radius stands for both when the other is not given, and neither goes
                // beyond the middle (SVG 1.1, 9.2).
                let given = |name: &str| node.attribute(name).is_some().then(|| at(name));
                let rx = given("rx").or_else(|| given("ry")).unwrap_or(Ok(0.0))?;
                let ry = given("ry").unwrap_or(Ok(rx))?;
                let round = rx.min(width / 2.0).max(0.0);
                if (round - ry.min(height / 2.0).max(0.0)).abs() > EVEN_WITHIN * round {
                    return Err("its corners are parts of an ellipse");
                }
                Ok(Geometry::Rect {
                    corner,
                    width,
                    height,
                    round,
                })
            }
            "line" => {
                let from = Point {
                    x: at("x1")?,
                    y: at("y1")?,
                };
                let to = Point {
                    x: at("x2")?,
                    y: at("y2")?,
                };
                Ok(Geometry::Path(vec![Chain {
                    points: vec![from, to],
                    ..Chain::default()
                }]))
            }
            "polyline" | "polygon" => {
                let points = geom::points(node.attribute("points").unwrap_or(""), self.budget)
                    .filter(|points| points.len() >= 2)
                    .ok_or(BROKEN)?;
                Ok(Geometry::Path(vec![Chain {
                    points,
                    closed: name == "polygon",
                    curved: false,
                }]))
            }
            "path" => self.path(node.attribute("d").unwrap_or("")),
            "use" => Err("it is a reference to another shape"),
            "image" => Err("it is a picture made of pixels"),
            _ => Err("it is of a kind that we don't read"),
        }
    }

    fn path(&mut self, text: &str) -> Result<Geometry, &'static str> {
        geom::path(text, self.budget)
            .filter(|pieces| !pieces.is_empty())
            .map(Geometry::Path)
            .ok_or("its path is unreadable")
    }

    fn label(&mut self, node: &Node, state: &State) {
        if state.hidden {
            return;
        }
        let mut content = String::new();
        let mut flaw = state.flaw;
        self.words(node, &mut content, &mut flaw);
        let place = |name: &str| coordinate(node, name);
        let at = match (place("x"), place("y")) {
            (Some(x), Some(y)) => Point { x, y },
            _ => {
                flaw = Some("its place is unreadable");
                Point::default()
            }
        };
        let size = state.font_size.unwrap_or_else(|| {
            flaw = Some("it has no readable font size");
            1.0
        });
        self.picture.labels.push(Label {
            content: content.split_whitespace().collect::<Vec<_>>().join(" "),
            at,
            size,
            anchor: state.anchor,
            matrix: state.matrix,
            flaw,
            inside: state.inside.clone(),
        });
    }

    /// The words of a text and of the pieces in it. The words of an element come before those of
    /// the pieces inside it, so a text with both is not in order and gets a flaw.
    fn words(&self, node: &Node, content: &mut String, flaw: &mut Option<&'static str>) {
        content.push_str(&node.text);
        let own = !node.text.trim().is_empty();
        for child in node.children.iter().filter_map(|id| self.tree.node(*id)) {
            let moved = ["x", "y", "dx", "dy", "rotate", "style", "font-size"]
                .iter()
                .any(|name| child.attribute(name).is_some());
            if child.name != "tspan" || own || moved || node.children.len() > 1 {
                *flaw = Some("it is a text made of several pieces");
            }
            self.words(child, content, flaw);
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]
    use super::*;

    fn read(size: &str, inside: &str) -> Result<Picture, &'static str> {
        let text = format!("<svg xmlns='http://www.w3.org/2000/svg' {size}>{inside}</svg>");
        Picture::parse(text.as_bytes(), &mut Budget::new(100_000))
    }

    const INCH: &str = "width='1in' height='1in' viewBox='0 0 1000 1000'";

    #[test]
    fn the_size_sets_the_scale() {
        let p = read(INCH, "<circle cx='500' cy='100' r='10'/>").unwrap();
        assert_eq!(p.width, 90.0);
        let at = p.shapes[0].matrix.apply(Point { x: 500.0, y: 100.0 });
        assert!((at.x - 45.0).abs() < 1e-9 && (at.y - 9.0).abs() < 1e-9);
        let mm = read("width='25.4mm' height='25.4mm' viewBox='0 0 1 1'", "").unwrap();
        assert!((mm.width - 90.0).abs() < 1e-9);
        for size in [
            "width='90' height='90' viewBox='0 0 9 9'",
            "width='1in' height='1in'",
        ] {
            assert_eq!(read(size, "").err(), Some(NO_SIZE));
        }
    }

    #[test]
    fn a_drawing_in_a_wider_frame_stays_in_the_middle() {
        let p = read(
            "width='2in' height='1in' viewBox='10 0 10 10'",
            "<rect x='10' width='1' height='1'/>",
        )
        .unwrap();
        let at = p.shapes[0].matrix.apply(Point { x: 10.0, y: 0.0 });
        assert!((at.x - 45.0).abs() < 1e-9 && at.y.abs() < 1e-9);
    }

    #[test]
    fn style_goes_before_attributes_and_is_passed_down() {
        let p = read(
            INCH,
            "<g id='copper1' fill='none' stroke='red'><g id='copper0' style='stroke-width:20'>\
             <circle id='a' r='50' fill='red' style='fill: none'/></g>\
             <rect width='1' height='1' stroke='none' fill='blue'/></g>",
        )
        .unwrap();
        let (ring, rect) = (&p.shapes[0], &p.shapes[1]);
        assert!(!ring.filled && ring.line == Some(20.0));
        assert_eq!(ring.ids().collect::<Vec<_>>(), ["a", "copper0", "copper1"]);
        assert!(rect.filled && rect.line.is_none());
    }

    #[test]
    fn what_cannot_be_read_says_why() {
        let p = read(
            INCH,
            "<style>.a{fill:none}</style><rect class='a' width='1' height='1'/>\
             <use href='#x'/><path d='M0 0 K'/><rect width='1'/><g clip-path='url(#c)'>\
             <circle r='1'/></g><g display='none'><circle r='1'/></g>",
        )
        .unwrap();
        assert_eq!(p.shapes.len(), 5);
        assert!(p.shapes.iter().all(|s| s.flaw.is_some()));
    }

    #[test]
    fn a_style_sheet_for_all_shapes_leaves_none_of_them_sure() {
        let with = |sheet: &str| {
            let inside = format!(
                "<style>{sheet}</style><circle r='1'/><circle class='a' r='1' fill='none'/>"
            );
            let picture = read(INCH, &inside).unwrap();
            picture
                .shapes
                .iter()
                .map(|s| s.flaw.is_some())
                .collect::<Vec<_>>()
        };
        for sheet in [
            "",
            ".a{fill:red}",
            "/* x{ */ .a, .b-1 {fill:red} @font-face{}",
        ] {
            assert_eq!(with(sheet), [false, true], "{sheet}");
        }
        for sheet in ["circle{fill:none}", ".a circle{fill:none}", "#b{}", "*{}"] {
            assert_eq!(with(sheet), [true, true], "{sheet}");
        }
        // We keep 10,000 bytes of a sheet, and a longer one may say anything.
        let long = ".a{fill:red}".repeat(1_000);
        assert_eq!(with(&long), [true, true]);
    }

    #[test]
    fn the_edges_of_shapes_run_around_them() {
        let p = read(
            INCH,
            "<rect x='10' y='20' width='30' height='40' rx='5'/><circle cx='9' cy='9' r='2'/>\
             <path d='M0 0H9V9z'/>",
        )
        .unwrap();
        let budget = &mut Budget::new(1_000);
        let corners = p.shapes[0].chains(budget).unwrap();
        let points = &corners[0].points;
        for (x, y) in [(15.0, 20.0), (40.0, 25.0), (35.0, 60.0), (10.0, 55.0)] {
            assert!(
                points.iter().any(|p| (p.x - x).hypot(p.y - y) < 1e-9),
                "{x} {y}"
            );
        }
        assert!(points
            .iter()
            .all(|p| (10.0..=40.0 + 1e-9).contains(&p.x) && (20.0..=60.0 + 1e-9).contains(&p.y)));
        let round = p.shapes[1].chains(budget).unwrap();
        assert!(round[0]
            .points
            .iter()
            .all(|p| ((p.x - 9.0).hypot(p.y - 9.0) - 2.0).abs() < 1e-9));
        // A copy of a path counts against the limit too.
        assert!(p.shapes[2].chains(&mut Budget::new(3)).is_none());
        assert!(p.shapes[2].chains(&mut Budget::new(4)).is_some());
    }

    #[test]
    fn a_text_has_its_words_place_and_size() {
        let p = read(
            INCH,
            "<text x='5' y='9' font-size='10' text-anchor='middle'>A &amp; B</text>",
        )
        .unwrap();
        let label = &p.labels[0];
        assert_eq!(label.content, "A & B");
        assert_eq!((label.at.x, label.at.y, label.size), (5.0, 9.0, 10.0));
        assert_eq!(label.anchor, HorizontalAnchor::Center);
        assert!(label.flaw.is_none());
    }
}
