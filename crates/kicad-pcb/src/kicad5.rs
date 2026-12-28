//! Boards of KiCad 4 and 5: the parsed tree is rewritten into the forms of KiCad 6 and newer
//! before the reader sees it.
//!
//! Every rewrite here is what KiCad 10.0.9, run as a program, wrote when it opened and saved a
//! board that we wrote by hand: `k5-board`, `k5-names`, and `k5-text` in `tests/boards`, each
//! beside its `-upgraded` copy. KiCad's source code was not read. A form that those boards do
//! not show is left as it is, so the reader drops it with a note.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::panic::{catch_unwind, AssertUnwindSafe};

use board_model::{Contour, Point, Segment};
use geo::algorithm::buffer::{BufferStyle, LineJoin};
use geo::{Buffer, Coord, LineString, Polygon};
use serde_json::Value;

use crate::project::{ProjectClass, ProjectRules};
use crate::sexpr::{Node, MAX_COORDINATE};

/// The `(version N)` values of KiCad 4 and 5 that we read. KiCad 10.0.9 saves our hand-written
/// board alike under each of them.
pub(crate) const VERSIONS: [u64; 6] = [
    4, 20_160_815, 20_170_123, 20_170_920, 20_171_114, 20_171_130,
];

/// The most net classes we take from one board.
const MAX_CLASSES: usize = 1024;
/// The class KiCad puts every net in, beneath any other.
const DEFAULT_CLASS: &str = "Default";
/// A 3D model's `(at (xyz ...))` is in inches (`k5-board`: 0.1 becomes an offset of 2.54 mm).
const MM_PER_INCH: f64 = 25.4;
/// How far the widened edge of a fill may stray from the true round one, in mm.
const GROW_TOLERANCE: f64 = 0.001;
/// The most we widen a fill by, in mm.
const MAX_GROW: f64 = 5.0;

/// What an old board says that the newer forms have no place for.
pub(crate) struct Old {
    /// The net classes and minimums, which newer KiCad keeps in the project file.
    pub rules: ProjectRules,
}

/// Rewrites a parsed board of KiCad 4 or 5 in place.
pub(crate) fn upgrade(root: &mut Node) -> Old {
    let layers = copper_layer_names(root);
    let rules = board_rules(root);
    via_drills(root);
    if let Node::List(items) = root {
        items.retain(|n| !matches!(n.head(), Some("host" | "page" | "net_class")));
    }
    rewrite(root, &layers);
    Old { rules }
}

/// KiCad 4 and 5 save no `drill` for a via that has its net class's drill. Writes it in: the
/// `uvia_drill` of the class for a micro via, else its `via_drill`. A net that no class lists is
/// in `Default`, whatever `setup` says (`kicad5.rs` tests have the numbers of our board). A via
/// whose class states no drill stays without one, and the reader reports it.
fn via_drills(root: &mut Node) {
    let mut default = [None, None];
    let mut of_net = HashMap::new();
    for class in root.children("net_class") {
        let drills = ["via_drill", "uvia_drill"].map(|key| {
            class
                .child(key)
                .and_then(|c| c.num(0))
                .filter(|v| *v > 0.0 && *v <= MAX_COORDINATE)
        });
        if class.str_at(0) == Some("Default") {
            default = drills;
        }
        for net in class.children("add_net").filter_map(|n| n.str_at(0)) {
            of_net.insert(net.to_string(), drills);
        }
    }
    let names: HashMap<String, String> = root
        .children("net")
        .filter_map(|n| Some((n.str_at(0)?.to_string(), n.str_at(1)?.to_string())))
        .collect();
    let Node::List(items) = root else { return };
    for via in items.iter_mut().filter(|n| n.head() == Some("via")) {
        if via.child("drill").is_some() {
            continue;
        }
        let drills = via
            .child("net")
            .and_then(|n| n.str_at(0))
            .and_then(|number| names.get(number))
            .and_then(|name| of_net.get(name))
            .unwrap_or(&default);
        let [through, micro] = *drills;
        let drill = if via.has_flag("micro") {
            micro
        } else {
            through
        };
        let Some(drill) = drill else {
            continue;
        };
        if let Node::List(fields) = via {
            fields.push(list("drill", vec![Node::Atom(drill.to_string().into())]));
        }
    }
}

fn atom(word: &str) -> Node {
    Node::Atom(word.into())
}

fn list(head: &str, args: Vec<Node>) -> Node {
    let mut items = vec![atom(head)];
    items.extend(args);
    Node::List(items)
}

fn yes(head: &str) -> Node {
    list(head, vec![atom("yes")])
}

fn point(head: &str, (x, y): (f64, f64)) -> Node {
    list(
        head,
        [x, y].map(|v| Node::Atom(v.to_string().into())).to_vec(),
    )
}

/// KiCad 4 and 5 let a copper layer be renamed, and their items then name it so. KiCad 10.0.9
/// gives the layer its standard name by its number (0 is `F.Cu`, 31 is `B.Cu`, and n between
/// them is `In<n>.Cu`) and keeps the old name as the layer's user name (`k5-names`). Rewrites
/// the layer table and returns the old names with their new ones.
fn copper_layer_names(root: &mut Node) -> HashMap<String, String> {
    let mut renamed = HashMap::new();
    let Node::List(items) = root else {
        return renamed;
    };
    let Some(Node::List(table)) = items.iter_mut().find(|n| n.head() == Some("layers")) else {
        return renamed;
    };
    for entry in table.iter_mut().skip(1) {
        let Node::List(fields) = entry else { continue };
        let number = fields
            .first()
            .and_then(Node::number)
            .filter(|n| n.fract() == 0.0 && (0.0..=31.0).contains(n));
        // The word `hide` after the kind is the editor's, and would read as a user name.
        if fields.get(3).and_then(Node::text) == Some("hide") {
            fields.remove(3);
        }
        let (Some(number), Some(old)) = (number, fields.get(1).and_then(Node::text)) else {
            continue;
        };
        let old = old.to_string();
        let new = match number as u8 {
            0 => "F.Cu".to_string(),
            31 => "B.Cu".to_string(),
            n => format!("In{n}.Cu"),
        };
        if old == new {
            continue;
        }
        if let Some(name) = fields.get_mut(1) {
            *name = Node::Str(new.clone());
        }
        if fields.len() == 3 {
            fields.push(Node::Str(old.clone()));
        }
        renamed.insert(old, new);
    }
    renamed
}

/// Rewrites one list and everything in it. The parser bounds the depth.
fn rewrite(node: &mut Node, layers: &HashMap<String, String>) {
    let head = node.head().map(str::to_string);
    if let Node::List(items) = node {
        for item in items.iter_mut() {
            if matches!(item, Node::List(_)) {
                rewrite(item, layers);
            }
        }
    }
    let Some(head) = head else { return };
    match head.as_str() {
        "layer" | "layers" => {
            if let Node::List(items) = node {
                for item in items.iter_mut().skip(1) {
                    if let Some(new) = item.text().and_then(|old| layers.get(old)) {
                        *item = Node::Str(new.clone());
                    }
                }
            }
        }
        // The head of a list is its first item, so argument `i` is item `i + 1`.
        "gr_text" => markup_item(node, 1, true),
        "fp_text" => {
            markup_item(node, 2, true);
            let unlocked = node.child("at").is_some_and(|at| at.has_flag("unlocked"));
            if unlocked {
                if let Node::List(items) = node {
                    items.push(yes("unlocked"));
                }
            }
        }
        // A net's name has overbars too, and no `%R`.
        "net" => markup_item(node, 2, false),
        "net_name" => markup_item(node, 1, false),
        "gr_arc" | "fp_arc" => arc(node),
        // KiCad 10.0.9, run on an old file of ours, fills a polygon on F.SilkS and none on
        // Edge.Cuts. The outline reads no fill, only the line.
        "gr_poly" | "fp_poly"
            if node.child("layer").and_then(|l| l.str_at(0)) != Some("Edge.Cuts") =>
        {
            fill(node)
        }
        "gr_circle" | "fp_circle" if node.child("width").and_then(|w| w.num(0)) == Some(0.0) => {
            fill(node)
        }
        "module" => {
            if let Node::List(items) = node {
                if let Some(first) = items.first_mut() {
                    *first = atom("footprint");
                }
                hidden_texts(items);
            }
        }
        "pad" => {
            if let Node::List(items) = node {
                for item in items.iter_mut() {
                    if item.head() == Some("thermal_width") {
                        *item = list("thermal_bridge_width", item.args().to_vec());
                    }
                }
            }
        }
        "attr" => {
            if let Node::List(items) = node {
                if items.iter().any(|n| n.text() == Some("virtual")) {
                    items.retain(|n| n.text() != Some("virtual"));
                    items.push(atom("exclude_from_pos_files"));
                    items.push(atom("exclude_from_bom"));
                }
            }
        }
        "model" => model(node),
        "zone" => zone(node),
        _ => {}
    }
}

/// Makes each hidden `user` text of a footprint the field that KiCad 10.0.9 saves for it: a hidden
/// one named `Field4`, `Field5`, and so on, in the file's order, empty ones too
/// (`k5-hidden-texts`). The numbers before 4 are those of KiCad's own fields.
fn hidden_texts(items: &mut [Node]) {
    let mut number = 4usize;
    for item in items {
        let hide = |n: &Node| matches!(n, Node::Atom(word) if word == "hide");
        // The text itself may be that word.
        let hidden = item.head() == Some("fp_text")
            && item.str_at(0) == Some("user")
            && item.args().iter().skip(2).any(hide);
        if !hidden {
            continue;
        }
        if let Node::List(text) = item {
            if let Some(head) = text.first_mut() {
                *head = atom("property");
            }
            if let Some(name) = text.get_mut(1) {
                *name = Node::Str(format!("Field{number}"));
            }
            // A field's text is a string, also when it is written like a word of the format.
            if let Some(Node::Atom(content)) = text.get(2) {
                let content = Node::Str(content.to_string());
                if let Some(slot) = text.get_mut(2) {
                    *slot = content;
                }
            }
            let mut at = 0usize;
            text.retain(|n| {
                at = at.saturating_add(1);
                at <= 3 || !hide(n)
            });
            text.push(yes("hide"));
        }
        number = number.saturating_add(1);
    }
}

/// Gives a list that draws an area the `(fill yes)` that newer files state.
fn fill(node: &mut Node) {
    if node.child("fill").is_none() {
        if let Node::List(items) = node {
            items.push(yes("fill"));
        }
    }
}

/// `(start CENTER) (end FIRST) (angle A)` as `(start FIRST) (mid ...) (end LAST)`. The angle
/// turns the first point about the center from the file's x axis toward its y axis (`k5-board`,
/// with angles of 90, -135, and -270 degrees). Other angles are left, so the arc is dropped.
fn arc(node: &mut Node) {
    if node.child("mid").is_some() {
        return;
    }
    let (Some(center), Some(first), Some(angle)) = (
        node.child("start").and_then(Node::pair),
        node.child("end").and_then(Node::pair),
        node.child("angle").and_then(|a| a.num(0)),
    ) else {
        return;
    };
    let near = |v: f64| v.abs() <= MAX_COORDINATE;
    let turns = angle.abs() > 0.0 && angle.abs() < 360.0;
    if !turns || ![center.0, center.1, first.0, first.1].into_iter().all(near) {
        return;
    }
    let turned = |degrees: f64| {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let (x, y) = (first.0 - center.0, first.1 - center.1);
        (center.0 + x * cos - y * sin, center.1 + x * sin + y * cos)
    };
    let (mid, last) = (turned(angle / 2.0), turned(angle));
    if let Node::List(items) = node {
        items.retain(|n| !matches!(n.head(), Some("start" | "end" | "angle")));
        items.push(point("start", first));
        items.push(point("mid", mid));
        items.push(point("end", last));
    }
}

fn model(node: &mut Node) {
    if node.child("offset").is_some() {
        return;
    }
    let Node::List(items) = node else { return };
    for item in items.iter_mut() {
        if item.head() != Some("at") {
            continue;
        }
        if let Some(at) = item.triple() {
            let xyz = at.map(|v| Node::Atom((v * MM_PER_INCH).to_string().into()));
            *item = list("offset", vec![list("xyz", xyz.to_vec())]);
        }
    }
}

fn zone(node: &mut Node) {
    let Node::List(items) = node else { return };
    // The segments of the old way of filling; KiCad 10.0.9 drops them and keeps the outlines.
    items.retain(|n| n.head() != Some("fill_segments"));
    for item in items.iter_mut() {
        let head = item.head().map(str::to_string);
        let Node::List(inner) = item else { continue };
        match head.as_deref() {
            Some("fill") => {
                inner.retain(|n| {
                    n.head() != Some("arc_segments")
                        && !(n.head() == Some("mode") && n.str_at(0) == Some("segment"))
                });
                let hatched = inner
                    .iter()
                    .any(|n| n.head() == Some("mode") && n.str_at(0) == Some("hatch"));
                if hatched {
                    for (name, value) in [
                        ("hatch_border_algorithm", "hatch_thickness"),
                        ("hatch_min_hole_area", "0.15"),
                    ] {
                        if !inner.iter().any(|n| n.head() == Some(name)) {
                            inner.push(list(name, vec![atom(value)]));
                        }
                    }
                }
            }
            // An old rule area has no word on pads and footprints: they are allowed.
            Some("keepout") => {
                for name in ["pads", "footprints"] {
                    if !inner.iter().any(|n| n.head() == Some(name)) {
                        inner.push(list(name, vec![atom("allowed")]));
                    }
                }
            }
            _ => {}
        }
    }
}

/// Rewrites the string that is item `index` of a list.
fn markup_item(node: &mut Node, index: usize, fields: bool) {
    let Node::List(items) = node else { return };
    let Some(item) = items.get_mut(index) else {
        return;
    };
    if let Some(text) = item.text() {
        let new = markup(text, fields);
        if new != text {
            *item = Node::Str(new);
        }
    }
}

/// A string of KiCad 4 or 5 in today's markup (`k5-text`). A `~` starts and ends an overbar,
/// which also ends before a space, `)`, or `}`; `~~` is one tilde; a string that is only `~`, or
/// that already holds `~{`, is left. With `fields`, `%R` and `%V` become the variables of the
/// footprint's reference and value.
fn markup(text: &str, fields: bool) -> String {
    let mut out = text.to_string();
    if text != "~" && text.contains('~') && !text.contains("~{") {
        out.clear();
        let mut chars = text.chars().peekable();
        let mut open = false;
        while let Some(c) = chars.next() {
            if c == '~' {
                if chars.next_if_eq(&'~').is_some() {
                    out.push('~');
                } else if open {
                    out.push('}');
                    open = false;
                } else {
                    out.push_str("~{");
                    open = true;
                }
                continue;
            }
            if open && matches!(c, ' ' | ')' | '}') {
                out.push('}');
                open = false;
            }
            out.push(c);
        }
        if open {
            out.push('}');
        }
    }
    if fields && out.contains('%') {
        out = out.replace("%R", "${REFERENCE}").replace("%V", "${VALUE}");
    }
    out
}

/// The net classes and minimums of an old board, as a project file of KiCad 10.0.9 holds them
/// after it saves the board (`k5-board`).
fn board_rules(root: &Node) -> ProjectRules {
    let mut rules = ProjectRules::default();
    let mut seen = BTreeSet::new();
    for class in root.children("net_class") {
        let Some(name) = class.str_at(0).filter(|n| !n.is_empty()) else {
            rules
                .problems
                .push("A net class without a name is omitted".into());
            continue;
        };
        if rules.classes.len() >= MAX_CLASSES || !seen.insert(name) {
            rules.problems.push(format!(
                "A net class named {name:?} is omitted: a second one of its name, or past the \
                 {MAX_CLASSES} we read"
            ));
            continue;
        }
        let value = |key: &str| {
            class
                .child(key)
                .and_then(|c| c.num(0))
                .filter(|v| (0.0..=MAX_COORDINATE).contains(v))
        };
        rules.classes.push(ProjectClass {
            name: name.to_string(),
            clearance: value("clearance"),
            track_width: value("trace_width"),
            via_diameter: value("via_dia"),
            via_drill: value("via_drill"),
            diff_pair_width: value("diff_pair_width"),
            diff_pair_gap: value("diff_pair_gap"),
            priority: (name != DEFAULT_CLASS).then_some(-1),
            nets: class
                .children("add_net")
                .filter_map(|n| n.str_at(0))
                .map(|n| markup(n, false))
                .collect(),
        });
    }
    let setup = root.child("setup");
    let mut minimums = BTreeMap::new();
    for (old, new) in [
        ("trace_min", "min_track_width"),
        ("via_min_size", "min_via_diameter"),
        ("via_min_drill", "min_through_hole_diameter"),
        ("uvia_min_size", "min_microvia_diameter"),
        ("uvia_min_drill", "min_microvia_drill"),
    ] {
        let value = setup
            .and_then(|s| s.child(old))
            .and_then(|c| c.num(0))
            .filter(|v| (0.0..=MAX_COORDINATE).contains(v))
            .and_then(serde_json::Number::from_f64);
        if let Some(value) = value {
            minimums.insert(new.to_string(), Value::Number(value));
        }
    }
    rules.minimums = minimums;
    rules
}

/// The corners of a contour of straight pieces.
fn ring(contour: &Contour) -> Option<LineString<f64>> {
    contour
        .segments
        .iter()
        .map(|s| match s {
            Segment::Line { from, .. } => Some(Coord {
                x: from.x,
                y: from.y,
            }),
            Segment::Arc { .. } => None,
        })
        .collect::<Option<Vec<_>>>()
        .map(LineString::new)
}

fn contour(ring: &LineString<f64>) -> Contour {
    let at = |c: &Coord<f64>| Point { x: c.x, y: c.y };
    Contour {
        segments: ring
            .0
            .windows(2)
            .filter_map(|w| {
                Some(Segment::Line {
                    from: at(w.first()?),
                    to: at(w.get(1)?),
                })
            })
            .collect(),
    }
}

/// The turn of one straight piece of a round corner of radius `by`, in radians. The engine makes
/// pieces of one to two times that.
fn corner_step(by: f64) -> f64 {
    (1.0 - (GROW_TOLERANCE / by).min(1.0)).acos()
}

/// The most corners that widening the old zone fills of one board may make.
const MAX_GROWN_CORNERS: usize = 10_000_000;
/// The most squares of [`Widening::crowds`] that the edges of one board's fills may pass through.
const MAX_PLACES: usize = 5_000_000;
/// The most work for edges that crowd together, over all fills of a board. The time the engine
/// takes for one crowded place grows with the third power of its edges (measured: 500 spokes that
/// meet at one point count about 100 million here, and take about 5 seconds).
const MAX_CROWD: u64 = 200_000_000;
/// The most edges in one square that are no crowd. The round clearance of a via has about ten
/// edges in a square.
const CROWD: u64 = 50;
/// The most crossings in the fills of one board. A saved fill has none, and the engine gets very
/// slow with a few hundred thousand of them.
const MAX_CROSSINGS: usize = 50_000;
/// The smallest square we look at together, in mm.
const MIN_PLACE: f64 = 0.1;

/// What is left for widening the zone fills of one board. Corners alone are no bound: a fill of
/// 2,000 corners can cross itself half a million times, or have every edge pass one point.
pub(crate) struct Widening {
    corners: usize,
    places: usize,
    crowd: u64,
    crossings: usize,
}

impl Default for Widening {
    fn default() -> Self {
        Widening {
            corners: MAX_GROWN_CORNERS,
            places: MAX_PLACES,
            crowd: MAX_CROWD,
            crossings: MAX_CROSSINGS,
        }
    }
}

impl Widening {
    /// Takes what widening this piece by `by` costs. False when that is more than is left, or when
    /// `by` is no width we widen by.
    pub(crate) fn allows(&mut self, outer: &Contour, holes: &[Contour], by: f64) -> bool {
        let edges: Vec<(Point, Point)> = std::iter::once(outer)
            .chain(holes)
            .flat_map(|c| &c.segments)
            .filter_map(|s| match s {
                Segment::Line { from, to } => Some((*from, *to)),
                Segment::Arc { .. } => None,
            })
            .collect();
        let left = grown_corners(edges.len(), by).and_then(|made| self.corners.checked_sub(made));
        let Some(left) = left else {
            return false;
        };
        self.corners = left;
        self.crowds(&edges, (2.0 * by).max(MIN_PLACE)).is_some()
    }

    /// Sorts the edges into squares of `size` and takes what each square costs. Edges whose
    /// widened bands can meet are in the same square or in squares next to each other.
    fn crowds(&mut self, edges: &[(Point, Point)], size: f64) -> Option<()> {
        // A conversion from a float saturates.
        let square = |v: f64| (v / size).floor() as i64;
        let mut places: Vec<(i64, i64, usize)> = Vec::new();
        for (i, &(from, to)) in edges.iter().enumerate() {
            let (a, b) = if from.x <= to.x {
                (from, to)
            } else {
                (to, from)
            };
            let columns = square(a.x)..=square(b.x);
            let rows = square(a.y.min(b.y))..=square(a.y.max(b.y));
            let most = columns
                .end()
                .abs_diff(*columns.start())
                .saturating_add(rows.end().abs_diff(*rows.start()))
                .saturating_add(1);
            self.places = self.places.checked_sub(usize::try_from(most).ok()?)?;
            // The height of the edge where it enters and leaves a column.
            let height = |x: f64| {
                let t = if b.x > a.x {
                    ((x - a.x) / (b.x - a.x)).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                a.y + t * (b.y - a.y)
            };
            for column in columns.clone() {
                let start = if column == *columns.start() {
                    a.y
                } else {
                    height(column as f64 * size)
                };
                let end = if column == *columns.end() {
                    b.y
                } else {
                    height(column.saturating_add(1) as f64 * size)
                };
                for row in square(start.min(end))..=square(start.max(end)) {
                    places.push((column, row, i));
                }
            }
        }
        places.sort_unstable();
        for here in places.chunk_by(|a, b| (a.0, a.1) == (b.0, b.1)) {
            let count = here.len() as u64;
            if count > CROWD {
                let cost = count.saturating_mul(count).saturating_mul(count);
                self.crowd = self.crowd.checked_sub(cost)?;
            }
            for (k, first) in here.iter().enumerate() {
                for second in here.iter().skip(k.saturating_add(1)) {
                    if let (Some(a), Some(b)) = (edges.get(first.2), edges.get(second.2)) {
                        if cross(*a, *b) {
                            self.crossings = self.crossings.checked_sub(1)?;
                        }
                    }
                }
            }
        }
        Some(())
    }
}

/// Whether two edges cross at a point inside both.
fn cross((a, b): (Point, Point), (c, d): (Point, Point)) -> bool {
    let side = |p: Point, q: Point, r: Point| (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
    side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0
}

/// The most corners that [`grow`] makes of an outline with `corners` corners: each becomes a half
/// turn at most. `None` for a width we do not widen by.
fn grown_corners(corners: usize, by: f64) -> Option<usize> {
    if !(by > 0.0 && by <= MAX_GROW) {
        return None;
    }
    let each = (std::f64::consts::PI / corner_step(by)).ceil() as usize;
    corners.checked_mul(each.saturating_add(1))
}

/// An old zone's `filled_polygon` is the middle of the pen that draws its edge: the copper
/// reaches `by` (half the zone's minimum width) further, with round corners, into holes too
/// (`k5-board`, where KiCad 10.0.9 saves the widened outline). `None` when the outline cannot be
/// widened.
pub(crate) fn grow(
    outer: &Contour,
    holes: &[Contour],
    by: f64,
) -> Option<Vec<(Contour, Vec<Contour>)>> {
    let shape = Polygon::new(ring(outer)?, holes.iter().map(ring).collect::<Option<_>>()?);
    let style = BufferStyle::new(by).line_join(LineJoin::Round(corner_step(by)));
    let grown = catch_unwind(AssertUnwindSafe(|| shape.buffer_with_style(style))).ok()?;
    let pieces: Vec<(Contour, Vec<Contour>)> = grown
        .0
        .iter()
        .map(|p| {
            (
                contour(p.exterior()),
                p.interiors().iter().map(contour).collect(),
            )
        })
        .collect();
    (!pieces.is_empty()).then_some(pieces)
}

#[cfg(test)]
mod tests {
    use super::{grown_corners, markup, Widening, MAX_CROSSINGS, MAX_CROWD, MAX_PLACES};
    use board_model::{Contour, Point, Segment};

    fn ring(points: &[(f64, f64)]) -> Contour {
        let at = |&(x, y): &(f64, f64)| Point { x, y };
        let next = points.iter().cycle().skip(1);
        Contour {
            segments: points
                .iter()
                .zip(next)
                .map(|(a, b)| Segment::Line {
                    from: at(a),
                    to: at(b),
                })
                .collect(),
        }
    }

    /// `count` points around a circle, `step` places on from one to the next.
    fn around(count: usize, step: usize, radius: impl Fn(usize) -> f64) -> Contour {
        let points: Vec<(f64, f64)> = (0..count)
            .map(|i| {
                let place = i * step % count;
                let turn = std::f64::consts::TAU * place as f64 / count as f64;
                (radius(i) * turn.cos(), radius(i) * turn.sin())
            })
            .collect();
        ring(&points)
    }

    #[test]
    fn a_fill_that_crosses_itself_everywhere_is_not_widened() {
        // Each edge of this star crosses 598 others: about 299,000 crossings.
        let star = around(1001, 300, |_| 20.0);
        let mut left = Widening::default();
        assert!(!left.allows(&star, &[], 0.125));
        assert_eq!(left.crossings, 0);
    }

    #[test]
    fn a_fill_whose_edges_all_pass_one_place_is_not_widened() {
        // No edge crosses another, and every second corner is within 0.05 mm of the middle.
        let spokes = around(4000, 1, |i| if i % 2 == 0 { 20.0 } else { 0.05 });
        let mut left = Widening::default();
        assert!(!left.allows(&spokes, &[], 0.125));
        assert_eq!(left.crossings, MAX_CROSSINGS);
    }

    #[test]
    fn a_large_plain_fill_with_many_holes_takes_little_of_the_limits() {
        let outer = ring(&[(-1.0, -1.0), (101.0, -1.0), (101.0, 101.0), (-1.0, 101.0)]);
        // 10,000 round clearances of 32 corners, 0.6 mm wide and 1 mm apart.
        let hole = around(32, 1, |_| 0.3);
        let holes: Vec<Contour> = (0..10_000)
            .map(|i| {
                let (dx, dy) = ((i % 100) as f64, (i / 100) as f64);
                let points: Vec<(f64, f64)> = hole
                    .segments
                    .iter()
                    .filter_map(|s| match s {
                        Segment::Line { from, .. } => Some((from.x + dx, from.y + dy)),
                        Segment::Arc { .. } => None,
                    })
                    .collect();
                ring(&points)
            })
            .collect();
        let mut left = Widening::default();
        assert!(left.allows(&outer, &holes, 0.1));
        assert_eq!(left.crossings, MAX_CROSSINGS);
        assert_eq!(left.crowd, MAX_CROWD);
        assert!(left.places > MAX_PLACES / 10 * 8);
    }

    #[test]
    fn a_width_that_is_no_pen_is_not_widened_by() {
        for by in [0.0, -1.0, 5.1, 1e9, f64::INFINITY, f64::NAN] {
            assert_eq!(grown_corners(4, by), None, "{by}");
        }
        assert_eq!(grown_corners(usize::MAX, 0.1), None);
        assert!(grown_corners(4, 0.1).is_some_and(|n| n < 200));
    }

    #[test]
    fn old_markup_becomes_new_markup() {
        // Each pair is what KiCad 10.0.9 saved for the old string.
        for (old, new) in [
            ("~AB", "~{AB}"),
            ("~AB~", "~{AB}"),
            ("a~~b", "a~b"),
            ("~AB CD", "~{AB} CD"),
            ("x~", "x~{}"),
            ("~~", "~"),
            ("~", "~"),
            ("~~~", "~~{}"),
            ("~A~B~C", "~{A}B~{C}"),
            ("~A)B", "~{A})B"),
            ("~A}B", "~{A}}B"),
            ("~(A)~", "~{(A})~{}"),
            ("~A~~B", "~{A~B}"),
            ("~A-B.C/D", "~{A-B.C/D}"),
            ("~{Q}", "~{Q}"),
            ("~A~{B}", "~A~{B}"),
            ("%R %V", "${REFERENCE} ${VALUE}"),
            ("%%R", "%${REFERENCE}"),
            ("a %r", "a %r"),
        ] {
            assert_eq!(markup(old, true), new, "{old}");
        }
        assert_eq!(markup("x%R", false), "x%R");
    }
}
