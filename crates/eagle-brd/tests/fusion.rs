//! Fusion Electronics test boards: every folder under tests/boards/fusion/ holds a board
//! (<name>.brd, Fusion's own XML export), its README.txt with the CC0 line and an
//! expected.json. This test reads each board and measures the model against the file, per
//! feature, within 0.001 mm. Features the reader does not read yet are recorded in the X-of-Y
//! table (printed, and written under .lane), not failed; features listed in
//! `MUST_PASS` fail the test when they fall short. Adding a design is copying its folder.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::indexing_slicing
)]

use board_model::{Contour, CopperItem, Hole, InputFormat, PadShape, ReadOutcome, Segment, Side};
use eagle_brd::Eagle;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const TOL: f64 = 0.001;
/// The saved plated drills are about 0.023 mm, so 0.001 mm would hide an error of 4%.
const SMALL_DRILL_TOL: f64 = 0.00001;
const DECLARATION: &str = "Original test board made for Dutchman Electronics. \
Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/";

/// Features the reader reads in full on every design. A design that falls short on one of
/// these fails the test. Raise this list as the reader learns more; never lower it.
const MUST_PASS: &[&str] = &[
    "outline size",
    "outline arcs",
    "cut-outs",
    "copper layer count",
    "stack thickness",
    "nets",
    "tracks",
    "track lengths",
    "track widths",
    "vias",
    "via diameter",
    "part count",
    "parts",
    "part values",
    "part packages",
    "part positions",
    "part rotations",
    "part sides",
    "pads per part",
    "pad positions",
    "pad sizes and shapes",
    "pad sides",
    "unplated holes",
    "plated pad drills",
    "polygons",
    "pour net names",
    "polygon boundary export",
    "via count",
    "hole counts",
    "mask expansion",
    "copper thickness",
    "dielectric thickness",
];

fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards/fusion")
}

fn designs() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir() && p.file_name().is_some_and(|n| n != "lib"))
        .collect();
    v.sort();
    v
}

/// One feature's score for one design.
#[derive(Default, Clone, Copy)]
struct Score {
    got: usize,
    of: usize,
}

#[derive(Default)]
struct Scores {
    table: BTreeMap<&'static str, Score>,
    /// Sections the expected.json holds that the model has no place for.
    not_measured: Vec<&'static str>,
}

impl Scores {
    fn add(&mut self, feature: &'static str, ok: bool) {
        let s = self.table.entry(feature).or_default();
        s.of += 1;
        s.got += usize::from(ok);
    }
    /// Counts `ok` of `of` items at once.
    fn add_many(&mut self, feature: &'static str, ok: usize, of: usize) {
        let s = self.table.entry(feature).or_default();
        s.of += of;
        s.got += ok.min(of);
    }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= TOL
}

fn f(v: &Value, key: &str) -> f64 {
    v.get(key).and_then(Value::as_f64).unwrap_or(f64::NAN)
}

fn list<'a>(v: &'a Value, path: &[&str]) -> &'a [Value] {
    let mut cur = v;
    for key in path {
        match cur.get(key) {
            Some(next) => cur = next,
            None => return &[],
        }
    }
    cur.as_array().map(Vec::as_slice).unwrap_or(&[])
}

fn norm_deg(a: f64) -> f64 {
    a.rem_euclid(360.0)
}

fn close_deg(a: f64, b: f64) -> bool {
    let d = norm_deg(a - b);
    d.min(360.0 - d) <= TOL
}

/// Points along a contour, arcs flattened finely enough for an area within 0.001 mm2.
fn flatten(c: &Contour) -> Vec<(f64, f64)> {
    let mut pts = Vec::new();
    for s in &c.segments {
        match s {
            Segment::Line { from, .. } => pts.push((from.x, from.y)),
            Segment::Arc {
                center,
                radius,
                start_deg,
                ..
            } => {
                let sweep = s.sweep_deg().unwrap_or(0.0);
                let n = 20_000;
                for i in 0..n {
                    let a = (start_deg + sweep * f64::from(i) / f64::from(n)).to_radians();
                    pts.push((center.x + radius * a.cos(), center.y + radius * a.sin()));
                }
            }
        }
    }
    pts
}

fn area(c: &Contour) -> f64 {
    let p = flatten(c);
    let mut sum = 0.0;
    for i in 0..p.len() {
        let (x1, y1) = p[i];
        let (x2, y2) = p[(i + 1) % p.len()];
        sum += x1 * y2 - x2 * y1;
    }
    sum.abs() / 2.0
}

fn bounds(c: &Contour) -> (f64, f64) {
    let p = flatten(c);
    let xs = p.iter().map(|q| q.0);
    let ys = p.iter().map(|q| q.1);
    let w = xs.clone().fold(f64::MIN, f64::max) - xs.fold(f64::MAX, f64::min);
    let h = ys.clone().fold(f64::MIN, f64::max) - ys.fold(f64::MAX, f64::min);
    (w, h)
}

/// A cut-out that is one whole circle: its center and diameter.
fn circle(c: &Contour) -> Option<(f64, f64, f64)> {
    match c.segments.as_slice() {
        [Segment::Arc {
            center,
            radius,
            start_deg,
            end_deg,
            ..
        }] if close_deg(*start_deg, *end_deg) => Some((center.x, center.y, radius * 2.0)),
        _ => None,
    }
}

fn layer_name(r: &ReadOutcome, i: usize) -> String {
    r.board
        .layers
        .get(i)
        .map(|l| l.name.clone())
        .unwrap_or_default()
}

fn net_of(item: &CopperItem) -> Option<&String> {
    match item {
        CopperItem::Track { net, .. }
        | CopperItem::TrackArc { net, .. }
        | CopperItem::Via { net, .. }
        | CopperItem::Pad { net, .. }
        | CopperItem::PolygonPad { net, .. }
        | CopperItem::Region { net, .. } => net.as_ref(),
    }
}

/// A saved tag's attribute, read from the one line the export writes the tag on.
fn attr<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!(" {key}=\"");
    let start = line.find(&needle)? + needle.len();
    let rest = line.get(start..)?;
    rest.get(..rest.find('"')?)
}

fn num_attr(line: &str, key: &str) -> Option<f64> {
    attr(line, key)?.parse().ok()
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Round,
    Long,
    Rect,
}

/// A pad as the exported library saves it, in package coordinates.
struct LibPad {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    drill: Option<f64>,
    kind: Kind,
    smd: bool,
}

/// The pads of every package in the exported file. A long pad is twice as long as its
/// diameter (the design rule psElongationLong is 100; Fusion's 3D export draws it so).
fn library_pads(brd: &str) -> BTreeMap<String, Vec<LibPad>> {
    let mut out: BTreeMap<String, Vec<LibPad>> = BTreeMap::new();
    let mut current: Option<String> = None;
    for line in brd.lines().map(str::trim) {
        if line.starts_with("<package ") {
            current = attr(line, "name").map(str::to_string);
            if let Some(name) = &current {
                out.entry(name.clone()).or_default();
            }
            continue;
        }
        if line.starts_with("</package>") {
            current = None;
            continue;
        }
        let Some(name) = &current else { continue };
        let (x, y) = (
            num_attr(line, "x").unwrap_or(f64::NAN),
            num_attr(line, "y").unwrap_or(f64::NAN),
        );
        let pad = if line.starts_with("<smd ") {
            LibPad {
                x,
                y,
                w: num_attr(line, "dx").unwrap_or(f64::NAN),
                h: num_attr(line, "dy").unwrap_or(f64::NAN),
                drill: None,
                kind: Kind::Rect,
                smd: true,
            }
        } else if line.starts_with("<pad ") {
            let d = num_attr(line, "diameter").unwrap_or(f64::NAN);
            let long = attr(line, "shape") == Some("long");
            LibPad {
                x,
                y,
                w: if long { 2.0 * d } else { d },
                h: d,
                drill: num_attr(line, "drill"),
                kind: if long { Kind::Long } else { Kind::Round },
                smd: false,
            }
        } else {
            continue;
        };
        out.entry(name.clone()).or_default().push(pad);
    }
    out
}

/// A placed part as the exported file saves it.
struct Element {
    name: String,
    package: String,
    x: f64,
    y: f64,
    mirror: bool,
    angle: f64,
}

fn elements(brd: &str) -> Vec<Element> {
    brd.lines()
        .map(str::trim)
        .filter(|l| l.starts_with("<element "))
        .filter_map(|l| {
            let rot = attr(l, "rot").unwrap_or("R0");
            let (mirror, rot) = match rot.strip_prefix('M') {
                Some(r) => (true, r),
                None => (false, rot),
            };
            Some(Element {
                name: attr(l, "name")?.to_string(),
                package: attr(l, "package")?.to_string(),
                x: num_attr(l, "x")?,
                y: num_attr(l, "y")?,
                mirror,
                angle: rot.strip_prefix('R')?.parse().ok()?,
            })
        })
        .collect()
}

/// A package-local point on the board: turned by the part's angle, then mirrored left to right
/// for a bottom-side part, then moved to the part's origin.
fn place(el: &Element, x: f64, y: f64) -> (f64, f64) {
    let (s, c) = el.angle.to_radians().sin_cos();
    let (px, py) = (c * x - s * y, s * x + c * y);
    (el.x + if el.mirror { -px } else { px }, el.y + py)
}

/// Width and height of a w x h box turned by `deg`.
fn turned(w: f64, h: f64, deg: f64) -> (f64, f64) {
    let (s, c) = deg.to_radians().sin_cos();
    (c.abs() * w + s.abs() * h, s.abs() * w + c.abs() * h)
}

/// A pad the reader drew for a part.
struct PadView {
    at: (f64, f64),
    shape: PadShape,
    extent: (f64, f64),
    hole: Option<f64>,
    layer: String,
}

fn pads_of(r: &ReadOutcome, owner: &str) -> Vec<PadView> {
    r.board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Pad {
                layer,
                at,
                shape,
                size_x,
                size_y,
                rotation_deg,
                hole,
                owner: Some(o),
                ..
            } if o == owner => Some(PadView {
                at: (at.x, at.y),
                shape: *shape,
                extent: turned(*size_x, *size_y, *rotation_deg),
                hole: match hole {
                    Some(Hole::Round { diameter }) => Some(*diameter),
                    _ => None,
                },
                layer: layer_name(r, *layer),
            }),
            _ => None,
        })
        .collect()
}

/// Pad values come from the same numbers the file saves, so they must agree much more
/// tightly than the board-scale tolerance.
fn same(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6
}

/// The saved layer names, by layer number.
fn layer_names(brd: &str) -> BTreeMap<String, String> {
    brd.lines()
        .map(str::trim)
        .filter(|l| l.starts_with("<layer "))
        .filter_map(|l| Some((attr(l, "number")?.to_string(), attr(l, "name")?.to_string())))
        .collect()
}

/// Export evidence only: these fixtures script axis-aligned rectangles. The saved
/// centerline is inset by half the stroke width from the intended outer copper edge.
/// This checks no computed pour fill or reader geometry.
fn polygon_boundary_matches(brd: &str, polygon: &Value) -> bool {
    let outline = list(polygon, &["outline"]);
    assert_eq!(outline.len(), 4);
    assert_eq!(
        polygon.get("outline_is").and_then(Value::as_str),
        Some(
            "the outer copper edge, as scripted; the saved .brd vertices may sit width/2 inside it"
        )
    );
    let names = layer_names(brd);
    let mut net = "";
    let mut selected = false;
    let mut vertices = Vec::new();
    let mut matched = 0;
    for line in brd.lines().map(str::trim) {
        if line.starts_with("<signal ") {
            net = attr(line, "name").unwrap();
        } else if line.starts_with("<polygon ") {
            selected = Some(net) == polygon.get("net").and_then(Value::as_str)
                && names.get(attr(line, "layer").unwrap()).map(String::as_str)
                    == polygon.get("layer").and_then(Value::as_str);
            if selected {
                matched += 1;
                if !close(num_attr(line, "width").unwrap(), f(polygon, "width"))
                    || !close(num_attr(line, "isolate").unwrap(), f(polygon, "isolate"))
                {
                    return false;
                }
            }
        } else if line.starts_with("<vertex ") && selected {
            if num_attr(line, "curve").is_some_and(|c| c != 0.0) {
                return false;
            }
            vertices.push((num_attr(line, "x").unwrap(), num_attr(line, "y").unwrap()));
        } else if line == "</polygon>" {
            selected = false;
        }
    }
    if matched != 1 || vertices.len() != outline.len() {
        return false;
    }
    let cx = vertices.iter().map(|p| p.0).sum::<f64>() / 4.0;
    let cy = vertices.iter().map(|p| p.1).sum::<f64>() / 4.0;
    let half = f(polygon, "width") / 2.0;
    vertices.iter().zip(outline).all(|((x, y), want)| {
        close(x + (x - cx).signum() * half, want[0].as_f64().unwrap())
            && close(y + (y - cy).signum() * half, want[1].as_f64().unwrap())
    })
}

fn measure(r: &ReadOutcome, e: &Value, brd: &str) -> Scores {
    let mut s = Scores::default();
    let board = &r.board;
    let b = e.get("board").unwrap_or(&Value::Null);

    // Outline: width, height, area (net of cut-outs).
    let (w, h) = bounds(&board.outline.outer);
    let a = area(&board.outline.outer) - board.outline.cutouts.iter().map(area).sum::<f64>();
    s.add(
        "outline size",
        close(w, f(b, "width")) && close(h, f(b, "height")) && close(a, f(b, "area_mm2")),
    );
    for arc in list(b, &["arcs"]) {
        let hit = board.outline.outer.segments.iter().any(|seg| match seg {
            Segment::Arc {
                center,
                radius,
                start_deg,
                end_deg,
                ..
            } => {
                let ends = [norm_deg(*start_deg), norm_deg(*end_deg)];
                let want = [f(arc, "start_deg"), f(arc, "end_deg")];
                close(center.x, f(arc, "cx"))
                    && close(center.y, f(arc, "cy"))
                    && close(*radius, f(arc, "r"))
                    && want.iter().all(|w| ends.iter().any(|e| close_deg(*e, *w)))
            }
            Segment::Line { .. } => false,
        });
        s.add("outline arcs", hit);
    }
    let found: Vec<_> = board.outline.cutouts.iter().filter_map(circle).collect();
    for c in list(b, &["cutouts"]) {
        let hit = found.iter().any(|(x, y, d)| {
            close(*x, f(c, "cx")) && close(*y, f(c, "cy")) && close(*d, f(c, "diameter"))
        });
        s.add("cut-outs", hit);
    }

    // Stack.
    let st = e.get("stack").unwrap_or(&Value::Null);
    let copper = board
        .layers
        .iter()
        .filter(|l| l.kind == board_model::LayerKind::Copper && l.position.is_some())
        .count();
    s.add(
        "copper layer count",
        f(st, "copper_layers") == copper as f64,
    );
    s.add(
        "stack thickness",
        board
            .thickness
            .is_some_and(|t| close(t, f(st, "total_thickness_mm"))),
    );
    for l in list(st, &["layers"]) {
        if l.get("type").and_then(Value::as_str) == Some("copper") {
            let name = l.get("name").and_then(Value::as_str).unwrap_or("");
            let hit = board.layers.iter().any(|x| {
                x.name == name
                    && x.position
                        .as_ref()
                        .is_some_and(|p| close(p.thickness, f(l, "thickness")))
            });
            s.add("copper thickness", hit);
        }
    }

    // Dielectric gaps can be measured from adjacent copper depths, even though the
    // neutral model cannot retain core/prepreg material names.
    let stack_layers = list(st, &["layers"]);
    for (i, l) in stack_layers.iter().enumerate() {
        if matches!(
            l.get("type").and_then(Value::as_str),
            Some("core" | "prepreg")
        ) {
            let before = stack_layers
                .get(i.saturating_sub(1))
                .and_then(|x| x.get("name"))
                .and_then(Value::as_str);
            let after = stack_layers
                .get(i + 1)
                .and_then(|x| x.get("name"))
                .and_then(Value::as_str);
            let position = |name| {
                board
                    .layers
                    .iter()
                    .find(|x| Some(x.name.as_str()) == name)
                    .and_then(|x| x.position.as_ref())
            };
            s.add(
                "dielectric thickness",
                match (position(before), position(after)) {
                    (Some(a), Some(b)) => close(b.depth - a.depth - a.thickness, f(l, "thickness")),
                    _ => false,
                },
            );
        }
    }

    // Parts: each field apart, then all of them together.
    let parts = list(e, &["parts", "list"]);
    if let Some(all) = e.get("parts") {
        s.add(
            "part count",
            f(all, "count") == board.components.len() as f64,
        );
    }
    for p in parts {
        let name = p.get("ref").and_then(Value::as_str).unwrap_or("");
        let found = board.components.iter().find(|c| c.designator == name);
        let side = |c: &board_model::Placement| match c.side {
            Side::Top => "top",
            _ => "bottom",
        };
        let fields = [
            (
                "part positions",
                found.is_some_and(|c| close(c.at.x, f(p, "x")) && close(c.at.y, f(p, "y"))),
            ),
            (
                "part rotations",
                found.is_some_and(|c| close_deg(c.rotation_deg, f(p, "rot"))),
            ),
            (
                "part sides",
                found.is_some_and(|c| p.get("side").and_then(Value::as_str) == Some(side(c))),
            ),
            (
                "part packages",
                found.is_some_and(|c| {
                    p.get("package").and_then(Value::as_str) == Some(c.footprint.as_str())
                }),
            ),
            (
                "part values",
                found.is_some_and(|c| {
                    p.get("value").and_then(Value::as_str) == Some(c.comment.as_str())
                }),
            ),
        ];
        let mut all = found.is_some();
        for (feature, ok) in fields {
            s.add(feature, ok);
            all &= ok;
        }
        s.add("parts", all);
    }

    // Pads of every part, against the package the file saves.
    let library = library_pads(brd);
    for el in elements(brd) {
        let Some(want) = library.get(&el.package) else {
            continue;
        };
        let got = pads_of(r, &el.name);
        s.add("pads per part", got.len() == want.len());
        let side = if el.mirror { "Bottom" } else { "Top" };
        for pad in want {
            let (x, y) = place(&el, pad.x, pad.y);
            let found = got.iter().find(|g| same(g.at.0, x) && same(g.at.1, y));
            s.add("pad positions", found.is_some());
            let (w, h) = turned(pad.w, pad.h, el.angle);
            s.add(
                "pad sizes and shapes",
                found.is_some_and(|g| {
                    same(g.extent.0, w)
                        && same(g.extent.1, h)
                        && match pad.kind {
                            Kind::Round => g.shape == PadShape::Round,
                            Kind::Long => g.shape == PadShape::Oval,
                            Kind::Rect => matches!(
                                g.shape,
                                PadShape::Rectangle | PadShape::RoundedRectangle { .. }
                            ),
                        }
                        && match (pad.drill, g.hole) {
                            (Some(a), Some(b)) => same(a, b),
                            (None, None) => true,
                            _ => false,
                        }
                }),
            );
            if pad.smd {
                s.add("pad sides", found.is_some_and(|g| g.layer == side));
            }
        }
    }

    // Nets (named by the copper that carries them).
    let nets: Vec<&String> = board.copper.iter().filter_map(net_of).collect();
    // Computed regions retain names of nets carried only by pours.
    let pour_nets: Vec<&str> = list(e, &["polygons", "list"])
        .iter()
        .filter_map(|p| p.get("net").and_then(Value::as_str))
        .collect();
    for n in list(e, &["nets", "names"]) {
        let name = n.as_str().unwrap_or("");
        if pour_nets.contains(&name) {
            s.add("pour net names", nets.iter().any(|x| x.as_str() == name));
        } else {
            s.add("nets", nets.iter().any(|x| x.as_str() == name));
        }
    }

    // Tracks.
    let tracks = e.get("tracks").unwrap_or(&Value::Null);
    let mut count = 0usize;
    let mut length: BTreeMap<String, f64> = BTreeMap::new();
    let mut widths: Vec<f64> = Vec::new();
    for item in &board.copper {
        let (layer, len, width) = match item {
            CopperItem::Track {
                layer,
                from,
                to,
                width,
                ..
            } => (*layer, (to.x - from.x).hypot(to.y - from.y), *width),
            CopperItem::TrackArc {
                layer,
                radius,
                start_deg,
                end_deg,
                width,
                ..
            } => (
                *layer,
                radius * (end_deg - start_deg).abs().to_radians(),
                *width,
            ),
            _ => continue,
        };
        count += 1;
        *length.entry(layer_name(r, layer)).or_default() += len;
        widths.push(width);
    }
    let want = tracks.get("count").and_then(Value::as_u64).unwrap_or(0) as usize;
    s.add_many("tracks", want.saturating_sub(count.abs_diff(want)), want);
    if let Some(Value::Object(map)) = tracks.get("length_by_layer") {
        for (layer, v) in map {
            let hit = length
                .get(layer)
                .is_some_and(|got| close(*got, v.as_f64().unwrap_or(f64::NAN)));
            s.add("track lengths", hit);
        }
    }
    for w in list(tracks, &["width_classes"]) {
        let w = w.as_f64().unwrap_or(f64::NAN);
        s.add("track widths", widths.iter().any(|x| close(*x, w)));
    }

    s.add(
        "net count",
        nets.iter().collect::<std::collections::BTreeSet<_>>().len() as f64
            == f(e.get("nets").unwrap_or(&Value::Null), "count"),
    );

    // Vias.
    s.add(
        "via count",
        board
            .copper
            .iter()
            .filter(|c| matches!(c, CopperItem::Via { .. }))
            .count() as f64
            == f(e.get("vias").unwrap_or(&Value::Null), "count"),
    );
    for v in list(e, &["vias", "list"]) {
        if let Some(ids) = v.get("span_eagle_layers").and_then(Value::as_array) {
            let ordinal = v.get("span_ordinal").and_then(Value::as_array).unwrap();
            let active = [1, 2, 15, 16];
            for (id, index) in ids.iter().zip(ordinal) {
                assert_eq!(
                    id.as_u64(),
                    active.get(index.as_u64().unwrap() as usize - 1).copied()
                );
            }
        }
        let span = v.get("span_ordinal").and_then(Value::as_array).map(|a| {
            let n = |i: usize| a.get(i).and_then(Value::as_u64).unwrap_or(0) as usize;
            (n(0).saturating_sub(1), n(1).saturating_sub(1))
        });
        let hit = board.copper.iter().any(|c| match c {
            CopperItem::Via {
                at, drill, layers, ..
            } => {
                let copper_last = copper.saturating_sub(1);
                let span_ok = match (span, layers) {
                    (None, None) => true,
                    (None, Some(l)) => *l == (0, copper_last),
                    (Some(want), Some(l)) => want == *l,
                    (Some(_), None) => false,
                };
                close(at.x, f(v, "x"))
                    && close(at.y, f(v, "y"))
                    && close(*drill, f(v, "drill"))
                    && span_ok
            }
            _ => false,
        });
        s.add("vias", hit);
        // A via without a saved diameter expects the ring that Fusion's Gerbers hold.
        let want = v
            .get("diameter")
            .and_then(Value::as_f64)
            .unwrap_or_else(|| {
                v.pointer("/ring_diameter_in_fusion_gerbers/Top")
                    .and_then(Value::as_f64)
                    .unwrap_or(f64::NAN)
            });
        let ring = board.copper.iter().any(|c| match c {
            CopperItem::Via { at, diameter, .. } => {
                close(at.x, f(v, "x")) && close(at.y, f(v, "y")) && close(*diameter, want)
            }
            _ => false,
        });
        s.add("via diameter", ring);
    }

    // Holes: unplated board holes and plated pad drills, as sorted diameter lists. The plated
    // drills are compared with Fusion's own STEP export: the saved library holds every scripted
    // length times 0.0254, so the scripted drill is in neither file.
    let mut unplated = Vec::new();
    let mut plated = Vec::new();
    for c in &board.copper {
        let (hole, is_plated) = match c {
            CopperItem::Pad { hole, plated, .. } | CopperItem::PolygonPad { hole, plated, .. } => {
                (hole, *plated)
            }
            _ => continue,
        };
        if let Some(Hole::Round { diameter }) = hole {
            if is_plated {
                plated.push(*diameter);
            } else {
                unplated.push(*diameter);
            }
        }
    }
    for (key, values, tolerance, got, feature) in [
        (
            "unplated",
            "diameters",
            TOL,
            &mut unplated,
            "unplated holes",
        ),
        (
            "plated_pad_drills",
            "diameters_in_fusion_step",
            SMALL_DRILL_TOL,
            &mut plated,
            "plated pad drills",
        ),
    ] {
        let mut want: Vec<f64> = list(e, &["holes", key, values])
            .iter()
            .map(|d| d.as_f64().unwrap_or(f64::NAN))
            .collect();
        want.sort_by(f64::total_cmp);
        got.sort_by(f64::total_cmp);
        let ok = want
            .iter()
            .enumerate()
            .filter(|(i, w)| got.get(*i).is_some_and(|g| (g - **w).abs() <= tolerance))
            .count();
        let ok = if got.len() == want.len() { ok } else { 0 };
        s.add_many(feature, ok, want.len());
    }

    for key in ["unplated", "plated_pad_drills"] {
        let section = e
            .get("holes")
            .and_then(|h| h.get(key))
            .unwrap_or(&Value::Null);
        let got = if key == "unplated" {
            unplated.len()
        } else {
            plated.len()
        };
        s.add("hole counts", got as f64 == f(section, "count"));
    }

    // Polygons by layer.
    if let Some(Value::Object(map)) = e.get("polygons").and_then(|p| p.get("count_by_layer")) {
        for (layer, n) in map {
            let want = n.as_u64().unwrap_or(0) as usize;
            let got = board
                .copper
                .iter()
                .filter(|c| matches!(c, CopperItem::Region { layer: l, .. } if layer_name(r, *l) == *layer))
                .count();
            s.add_many("polygons", want.saturating_sub(got.abs_diff(want)), want);
        }
    }

    // Saved boundaries remain an independent check of the export edge rule.
    for polygon in list(e, &["polygons", "list"]) {
        if polygon.get("outline").is_some() {
            s.add(
                "polygon boundary export",
                polygon_boundary_matches(brd, polygon),
            );
        }
    }

    // Texts.
    for t in list(e, &["texts"]) {
        let string = t.get("string").and_then(Value::as_str).unwrap_or("");
        let layer = t.get("layer").and_then(Value::as_str).unwrap_or("");
        let hit = board.texts.iter().any(|x| {
            x.content == string
                && layer_name(r, x.layer) == layer
                && close(x.at.x, f(t, "x"))
                && close(x.at.y, f(t, "y"))
                && close_deg(x.rotation_deg, f(t, "rot"))
                && x.mirrored == t.get("mirrored").and_then(Value::as_bool).unwrap_or(false)
        });
        s.add("texts", hit);
    }

    if let Some(rules) = e.get("rules").and_then(Value::as_object) {
        for key in ["mlMinStopFrame", "mlMaxStopFrame"] {
            if let Some(want) = rules.get(key).and_then(Value::as_f64) {
                s.add(
                    "mask expansion",
                    board
                        .solder_mask_expansion
                        .is_some_and(|got| close(got, want)),
                );
            }
        }
        for key in rules.keys().filter(|k| {
            !matches!(
                k.as_str(),
                "mlMinStopFrame"
                    | "mlMaxStopFrame"
                    | "rlMinViaOuter"
                    | "rlMaxViaOuter"
                    | "rlMinPadTop"
                    | "rlMaxPadTop"
                    | "rlMinPadBottom"
                    | "rlMaxPadBottom"
                    | "mdWireWire"
                    | "mdWirePad"
                    | "mdWireVia"
                    | "mdPadPad"
                    | "mdPadVia"
                    | "mdViaVia"
                    | "mdSmdPad"
                    | "mdSmdVia"
                    | "mdSmdSmd"
                    | "mdCopperDimension"
            )
        }) {
            assert!(
                r.notes.iter().any(|n| n.message.contains(key)),
                "missing rule note: {key}"
            );
        }
    }

    // The model has no place for a schematic or for general design rules.
    if e.get("schematic").is_some_and(|v| !v.is_null()) {
        s.not_measured.push("schematic");
    }
    if e.get("rules").is_some_and(|v| !v.is_null()) {
        s.not_measured.push("design rules");
    }
    s
}

/// Every numeric leaf must have a measurement or an explicit gap policy. Paths are
/// printed so unrepresented schematic/rule/pour numbers remain reviewable.
fn numeric_coverage(value: &Value, path: &str, gaps: &mut Vec<String>) {
    match value {
        Value::Object(fields) => {
            for (key, value) in fields {
                numeric_coverage(value, &format!("{path}/{key}"), gaps);
            }
        }
        Value::Array(items) => {
            for value in items {
                numeric_coverage(value, &format!("{path}/*"), gaps);
            }
        }
        Value::Number(_) => {
            let gap = if path.starts_with("/schematic/") {
                Some("separate schematic is outside the board reader")
            } else if path.starts_with("/polygons/list/")
                && !path.ends_with("/outline/*/*")
                && !path.ends_with("/width")
                && !path.ends_with("/isolate")
            {
                Some("pour intent has no separate neutral-model field")
            } else if path.starts_with("/rules/")
                && !matches!(path, "/rules/mlMinStopFrame" | "/rules/mlMaxStopFrame")
            {
                Some("general rule values have no model field; via annulus affects the measured diameter")
            } else {
                None
            };
            if let Some(reason) = gap {
                gaps.push(format!("{path} = {value}: {reason}"));
            } else {
                const MEASURED: &str = r"
/board/width /board/height /board/area_mm2
/board/arcs/*/cx /board/arcs/*/cy /board/arcs/*/r
/board/arcs/*/start_deg /board/arcs/*/end_deg
/board/cutouts/*/cx /board/cutouts/*/cy /board/cutouts/*/diameter
/stack/copper_layers /stack/total_thickness_mm /stack/layers/*/thickness
/parts/count /parts/list/*/x /parts/list/*/y /parts/list/*/rot
/nets/count /tracks/count /tracks/width_classes/*
/vias/count /vias/list/*/x /vias/list/*/y /vias/list/*/drill /vias/list/*/diameter
/vias/list/*/span_ordinal/* /vias/list/*/span_eagle_layers/*
/holes/unplated/count /holes/unplated/diameters/*
/holes/plated_pad_drills/count /holes/plated_pad_drills/diameters/*
/holes/plated_pad_drills/diameters_in_fusion_step/*
/texts/*/x /texts/*/y /texts/*/rot
/rules/mlMinStopFrame /rules/mlMaxStopFrame
/polygons/list/*/outline/*/* /polygons/list/*/width /polygons/list/*/isolate
";
                assert!(
                    MEASURED.split_whitespace().any(|known| known == path)
                        || path.starts_with("/vias/list/*/ring_diameter_in_fusion_gerbers/")
                        || path.starts_with("/tracks/length_by_layer/")
                        || path.starts_with("/polygons/count_by_layer/"),
                    "unaccounted numeric field {path}"
                );
            }
        }
        _ => {}
    }
}

#[test]
fn every_design_has_its_files_and_the_cc0_line() {
    let all = designs();
    for name in [
        "f08-4layer",
        "f09-blind-buried",
        "f10-custom-part",
        "f11-schematic",
        "f12-design-rules",
    ] {
        assert!(
            all.iter().any(|d| d.file_name().unwrap() == name),
            "missing {name}"
        );
    }
    assert!(
        !all.is_empty(),
        "no Fusion designs under {}",
        dir().display()
    );
    for d in all {
        let name = d.file_name().unwrap().to_str().unwrap().to_string();
        if matches!(
            name.as_str(),
            "f08-4layer"
                | "f09-blind-buried"
                | "f10-custom-part"
                | "f11-schematic"
                | "f12-design-rules"
        ) {
            for extension in ["sch", "sch.scr", "dru", "step"] {
                assert!(d.join(format!("{name}.{extension}")).is_file());
            }
        }
        for file in [
            format!("{name}.brd"),
            format!("{name}.scr"),
            "expected.json".to_string(),
            "README.txt".to_string(),
        ] {
            assert!(d.join(&file).is_file(), "{name} lacks {file}");
        }
        // The scripts that call ../lib/fixtures.scr need the library folder beside them.
        let script = std::fs::read_to_string(d.join(format!("{name}.scr"))).unwrap();
        if script.contains("../lib/fixtures.scr") {
            for file in ["fixtures.lbr", "fixtures.scr"] {
                assert!(dir().join("lib").join(file).is_file(), "lib lacks {file}");
            }
        }
        let readme = std::fs::read_to_string(d.join("README.txt")).unwrap();
        assert!(
            readme.starts_with(DECLARATION),
            "{name}/README.txt must start with the CC0 line"
        );
        let lower = readme.to_ascii_lowercase();
        for private in ["/var/", "/home/", "/users/", "gd90-1", "buildq", "@"] {
            assert!(
                !lower.contains(private),
                "{name}/README.txt mentions {private}"
            );
        }
    }
}

#[test]
fn fusion_boards_against_expected_json() {
    let mut table: BTreeMap<&'static str, Score> = BTreeMap::new();
    let mut lines = Vec::new();
    let mut failures = Vec::new();
    for d in designs() {
        let name = d.file_name().unwrap().to_str().unwrap().to_string();
        let expected: Value =
            serde_json::from_slice(&std::fs::read(d.join("expected.json")).unwrap()).unwrap();
        let bytes = std::fs::read(d.join(format!("{name}.brd"))).unwrap();
        let r = Eagle
            .read(&bytes)
            .unwrap_or_else(|e| panic!("{name}: the reader refused the board: {e:?}"));
        let text = String::from_utf8_lossy(&bytes);
        let mut numeric_gaps = Vec::new();
        numeric_coverage(&expected, "", &mut numeric_gaps);
        lines.extend(
            numeric_gaps
                .into_iter()
                .map(|g| format!("  known gap: {g}")),
        );
        let scores = measure(&r, &expected, &text);
        let mut row = Vec::new();
        for (feature, sc) in &scores.table {
            row.push(format!("{feature} {} of {}", sc.got, sc.of));
            let total = table.entry(feature).or_default();
            total.got += sc.got;
            total.of += sc.of;
            // These exact source-file mismatches are documented in fusion.md. New
            // boards do not inherit exceptions, and any change to a gap fails review.
            let new_board = matches!(
                name.as_str(),
                "f08-4layer"
                    | "f09-blind-buried"
                    | "f10-custom-part"
                    | "f11-schematic"
                    | "f12-design-rules"
            );
            let gap_score = if new_board {
                match *feature {
                    "stack thickness" => Some((0, 1)),
                    "copper thickness" => Some((3, 4)),
                    _ => None,
                }
            } else if name == "f13-via-rings" {
                match *feature {
                    "stack thickness" => Some((0, 1)),
                    "copper thickness" => Some((3, 4)),
                    // Via B is saved with a ring smaller than its hole.
                    "via diameter" => Some((5, 6)),
                    _ => None,
                }
            } else {
                None
            };
            if let Some(want) = gap_score {
                assert_eq!((sc.got, sc.of), want, "{name}: changed known gap {feature}");
            }
            let recorded_export_gap = gap_score.is_some();
            if MUST_PASS.contains(feature) && sc.got != sc.of && !recorded_export_gap {
                failures.push(format!("{name}: {feature} {} of {}", sc.got, sc.of));
            }
        }
        lines.push(format!("{name}: {}", row.join(", ")));
        if !scores.not_measured.is_empty() {
            lines.push(format!(
                "  not measured: {}",
                scores.not_measured.join(", ")
            ));
        }
        for n in &r.notes {
            lines.push(format!("  note: {}", n.message));
        }
    }
    let mut out = String::from("Fusion Electronics boards, read by eagle-brd\n\n");
    for l in &lines {
        out.push_str(l);
        out.push('\n');
    }
    out.push_str("\nAll designs:\n");
    for (feature, sc) in &table {
        out.push_str(&format!("  {feature}: {} of {}\n", sc.got, sc.of));
    }
    println!("{out}");
    let target = dir().join("../../../../../.lane/fusion-table.txt");
    let _ = std::fs::write(target, &out);
    assert!(
        failures.is_empty(),
        "features that must pass fell short:\n{}",
        failures.join("\n")
    );
}

#[test]
fn circular_cutouts_on_the_dimension_layer() {
    fn read(plain: &str) -> ReadOutcome {
        let xml = format!(
            "<eagle version=\"9.7.0\"><drawing><board><plain>\
<wire x1=\"0\" y1=\"0\" x2=\"20\" y2=\"0\" width=\"0\" layer=\"20\"/>\
<wire x1=\"20\" y1=\"0\" x2=\"20\" y2=\"10\" width=\"0\" layer=\"20\"/>\
<wire x1=\"20\" y1=\"10\" x2=\"0\" y2=\"10\" width=\"0\" layer=\"20\"/>\
<wire x1=\"0\" y1=\"10\" x2=\"0\" y2=\"0\" width=\"0\" layer=\"20\"/>{plain}\
</plain></board></drawing></eagle>"
        );
        Eagle.read(xml.as_bytes()).unwrap()
    }
    let r = read("<circle x=\"5\" y=\"5\" radius=\"1.5\" width=\"0\" layer=\"20\"/>");
    let cuts: Vec<_> = r.board.outline.cutouts.iter().filter_map(circle).collect();
    assert_eq!(cuts, vec![(5.0, 5.0, 3.0)]);
    assert!(r
        .notes
        .iter()
        .all(|n| !n.message.contains("circle on layer 20")));
    // Straddling the edge, negative width, zero or hostile radius: not a cut-out.
    for bad in [
        "<circle x=\"19.5\" y=\"5\" radius=\"1.5\" width=\"0\" layer=\"20\"/>",
        "<circle x=\"50\" y=\"50\" radius=\"1\" width=\"0\" layer=\"20\"/>",
        "<circle x=\"5\" y=\"5\" radius=\"1\" width=\"-1\" layer=\"20\"/>",
        "<circle x=\"5\" y=\"5\" radius=\"0\" width=\"0\" layer=\"20\"/>",
        "<circle x=\"5\" y=\"5\" radius=\"NaN\" width=\"0\" layer=\"20\"/>",
        "<circle x=\"5\" y=\"5\" radius=\"1e300\" width=\"0\" layer=\"20\"/>",
        "<circle x=\"5\" y=\"5\" layer=\"20\"/>",
    ] {
        let r = read(bad);
        assert!(r.board.outline.cutouts.is_empty(), "{bad}");
        assert!(!r.notes.is_empty(), "{bad}");
    }
}

/// The recorded drill is a measurement of Fusion's STEP export, and it is the scripted drill
/// times 0.0254. A corrected export would change both and fail here.
#[test]
fn plated_drill_records_match_the_fusion_step_exports() {
    let mut drills = 0;
    for d in designs() {
        let name = d.file_name().unwrap().to_str().unwrap().to_string();
        let expected: Value =
            serde_json::from_slice(&std::fs::read(d.join("expected.json")).unwrap()).unwrap();
        let scripted = list(&expected, &["holes", "plated_pad_drills", "diameters"]);
        let measured = list(
            &expected,
            &["holes", "plated_pad_drills", "diameters_in_fusion_step"],
        );
        assert_eq!(scripted.len(), measured.len(), "{name}");
        if measured.is_empty() {
            continue;
        }
        // Lengths in these STEP files are centimeters.
        let step = std::fs::read_to_string(d.join(format!("{name}.step"))).unwrap();
        let cylinders: Vec<f64> = step
            .lines()
            .filter(|l| l.contains("CYLINDRICAL_SURFACE("))
            .filter_map(|l| {
                let radius = l.rsplit(',').next()?.trim_end_matches(");");
                Some(radius.parse::<f64>().ok()? * 20.0)
            })
            .collect();
        for (scripted, measured) in scripted.iter().zip(measured) {
            let (scripted, measured) = (scripted.as_f64().unwrap(), measured.as_f64().unwrap());
            assert!(
                cylinders.iter().any(|d| same(*d, measured)),
                "{name}: no {measured} mm cylinder in the STEP export"
            );
            assert!(
                (scripted * 0.0254 - measured).abs() <= SMALL_DRILL_TOL,
                "{name}"
            );
            drills += 1;
        }
    }
    assert_eq!(drills, 16);
}

#[test]
fn signal_geometry_and_contact_references_keep_their_net() {
    let xml = include_str!("boards/fusion/f03-smd/f03-smd.brd");
    let b = Eagle.read(xml.as_bytes()).unwrap().board;
    assert!(b
        .copper
        .iter()
        .any(|c| matches!(c, CopperItem::Track { net: Some(n), .. } if n == "SIG")));
    assert!(b
        .copper
        .iter()
        .any(|c| matches!(c, CopperItem::Via { net: Some(n), .. } if n == "SIG")));
    // This saved fixture has no contactref; do not infer connectivity from proximity.
    assert!(b
        .copper
        .iter()
        .any(|c| matches!(c, CopperItem::Pad { net: None, .. })));
    // Add one explicit contact to the same existing package, without changing geometry.
    let xml = xml.replace(
        "<signal name=\"SIG\">",
        "<signal name=\"SIG\"><contactref element=\"R1\" pad=\"1\"/>",
    );
    let b = Eagle.read(xml.as_bytes()).unwrap().board;
    assert!(b
        .copper
        .iter()
        .any(|c| matches!(c, CopperItem::Pad { net: Some(n), owner: Some(o), .. } if n == "SIG" && o == "R1")));
}

/// The public RedBot board lists one pad of its GND signal twice.
#[test]
fn a_repeated_contact_keeps_its_net_and_a_contested_one_has_none() {
    let saved = include_str!("boards/fusion/f03-smd/f03-smd.brd");
    let contact = r#"<contactref element="R1" pad="1"/>"#;
    let named = |xml: &str| {
        let out = Eagle.read(xml.as_bytes()).unwrap();
        let pads = out
            .board
            .copper
            .iter()
            .filter(|c| matches!(c, CopperItem::Pad { net: Some(_), .. }))
            .count();
        let warned = out
            .notes
            .iter()
            .any(|n| n.message == "1 pads are listed in more than one signal; read without a net");
        (pads, warned)
    };
    let sig = "<signal name=\"SIG\">";
    let twice = saved.replace(sig, &format!("{sig}{contact}{contact}"));
    assert_eq!(named(&twice), (1, false));
    let contested = saved.replace(
        sig,
        &format!("<signal name=\"GND\">{contact}</signal>{sig}{contact}{contact}"),
    );
    assert_eq!(named(&contested), (0, true));
}

#[test]
fn omitted_rules_have_named_notes_with_a_serial_comma() {
    let xml = r#"<eagle version="9"><drawing><board><plain/>
<designrules><param name="mdWireWire" value="0.2mm"/>
<param name="mdSmdPad" value="0.2mm"/>
<param name="rlMinMicroViaOuter" value="0.2mm"/>
<param name="rlMaxMicroViaOuter" value="0.2mm"/></designrules>
</board></drawing></eagle>"#;
    let out = Eagle.read(xml.as_bytes()).unwrap();
    assert!(out.notes.iter().any(|note| note.message
        == "Design rules not represented: rlMaxMicroViaOuter and rlMinMicroViaOuter"));
}

#[test]
fn f06_polygon_vertices_reach_the_scripted_edge_with_half_width() {
    let d = dir().join("f06-polygon");
    let expected: Value =
        serde_json::from_slice(&std::fs::read(d.join("expected.json")).unwrap()).unwrap();
    let polygon = &expected["polygons"]["list"][0];
    let brd = std::fs::read_to_string(d.join("f06-polygon.brd")).unwrap();
    assert!(polygon_boundary_matches(&brd, polygon));
    // A boundary error larger than the tolerance must fail, even with the right count.
    assert!(!polygon_boundary_matches(
        &brd.replace("x=\"28.1\"", "x=\"28.102\""),
        polygon
    ));
}

#[test]
fn refreshed_four_layer_exports_keep_saved_foil_and_dielectric_values() {
    for name in [
        "f08-4layer",
        "f09-blind-buried",
        "f10-custom-part",
        "f11-schematic",
        "f12-design-rules",
    ] {
        let bytes = std::fs::read(dir().join(name).join(format!("{name}.brd"))).unwrap();
        let r = Eagle.read(&bytes).unwrap();
        let stack = board_model::copper_stack(&r.board.layers);
        assert_eq!(stack.len(), 4, "{name}");
        let mut positions = Vec::new();
        for (layer, (name, depth, thickness)) in stack.iter().zip([
            ("Top", 0.0, 0.035),
            ("Route2", 0.235, 0.0175),
            ("Route15", 1.2525, 0.035),
            ("Bottom", 1.4875, 0.035),
        ]) {
            assert_eq!(layer.name, name);
            let position = layer.position.as_ref().unwrap();
            assert!(close(position.depth, depth));
            assert!(close(position.thickness, thickness));
            positions.push(position);
        }
        for (pair, gap) in positions.windows(2).zip([0.2, 1.0, 0.2]) {
            assert!(close(
                pair[1].depth - pair[0].depth - pair[0].thickness,
                gap
            ));
        }
        assert!(close(r.board.thickness.unwrap(), 1.5225), "{name}");
    }
}

#[test]
fn computed_pours_match_each_fusion_step_reference() {
    for d in designs() {
        let name = d.file_name().unwrap().to_str().unwrap();
        let expected: Value =
            serde_json::from_slice(&std::fs::read(d.join("expected.json")).unwrap()).unwrap();
        let bytes = std::fs::read(d.join(format!("{name}.brd"))).unwrap();
        let r = Eagle.read(&bytes).unwrap();
        let regions: Vec<_> = r
            .board
            .copper
            .iter()
            .filter_map(|c| match c {
                CopperItem::Region {
                    layer,
                    contour,
                    holes,
                    net,
                } => Some((layer, contour, holes, net)),
                _ => None,
            })
            .collect();
        let pours = list(&expected, &["polygons", "list"]);
        assert_eq!(regions.len(), pours.len(), "{name}: region count");
        for (layer, contour, holes, net) in regions {
            assert_eq!(layer_name(&r, *layer), "Top", "{name}: pour layer");
            assert_eq!(net.as_deref(), Some("GND"), "{name}: pour net");
            // Each STEP cap and its entity IDs are measured in docs/eagle/fusion.md.
            let reference = 119.99061173813615;
            let got = area(contour) - holes.iter().map(area).sum::<f64>();
            assert!((got - reference).abs() / reference < 0.005, "{name}: {got}");
            assert!(holes.is_empty(), "{name}: unbroken STEP pour has no holes");
            let points = flatten(contour);
            let extent = [
                points.iter().map(|p| p.0).fold(f64::INFINITY, f64::min),
                points.iter().map(|p| p.1).fold(f64::INFINITY, f64::min),
                points.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max),
                points.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max),
            ];
            for (got, want) in extent.into_iter().zip([28.0, 16.0, 40.0, 26.0]) {
                assert!(close(got, want), "{name}: bound {got}, expected {want}");
            }
        }
        assert!(r.notes.iter().all(|n| {
            !n.message.contains("unresolved polygon")
                && !n.message.contains("thermal reliefs")
                && !n.message.contains("hatch rendered solid")
        }));
    }
}

/// The rings in f13's expected.json were read from the Gerbers that Fusion made.
#[test]
fn fusion_keeps_saved_via_rings_on_outer_layers() {
    let xml = include_str!("boards/fusion/f13-via-rings/f13-via-rings.brd");
    let rings = |xml: &str| {
        let r = Eagle.read(xml.as_bytes()).unwrap();
        let mut rings: Vec<_> = r
            .board
            .copper
            .iter()
            .filter_map(|c| match c {
                CopperItem::Via { at, diameter, .. } => Some((at.x, *diameter)),
                _ => None,
            })
            .collect();
        rings.sort_by(|a, b| a.0.total_cmp(&b.0));
        (rings.into_iter().map(|r| r.1).collect::<Vec<_>>(), r.notes)
    };
    let check = |got: Vec<f64>, want: [f64; 6]| {
        assert_eq!(got.len(), want.len());
        assert!(
            got.iter().zip(want).all(|(g, w)| close(*g, w)),
            "{got:?}, expected {want:?}"
        );
    };
    let (got, notes) = rings(xml);
    // The second ring, saved at 0.254, is smaller than its 0.508 hole: no copper is left.
    check(got, [0.254, 0.508, 0.7064, 0.4, 0.6, 0.8]);
    for message in [
        "1 via diameters taken from annulus rules",
        "5 vias drawn with their outer ring on inner layers too",
        "1 vias saved with a ring smaller than their hole",
    ] {
        assert!(
            notes.iter().any(|n| n.message.starts_with(message)),
            "missing note: {message}"
        );
    }
    // Eagle 9.2.2 raised a smaller saved ring to the outer rule.
    let older = xml.replacen("<eagle version=\"9.7.0\">", "<eagle version=\"9.2.2\">", 1);
    assert_ne!(older, xml);
    check(
        rings(&older).0,
        [0.6064, 0.9144, 0.7064, 0.7064, 0.7064, 0.8],
    );
    // A via that reaches neither outer layer takes the inner rule.
    let buried = xml.replacen("extent=\"1-16\"", "extent=\"2-15\"", 1);
    assert_ne!(buried, xml);
    check(rings(&buried).0, [0.6064, 0.508, 0.7064, 0.4, 0.6, 0.8]);
}

/// These saved exports measure solid, unconnected pours, not thermal spokes or grids.
#[test]
fn all_eleven_fusion_boards_have_no_thermal_or_hatch_reference() {
    // f13 has no pour; its vias are measured in fusion_keeps_saved_via_rings_on_outer_layers.
    let all: Vec<_> = designs()
        .into_iter()
        .filter(|d| !d.ends_with("f13-via-rings"))
        .collect();
    assert_eq!(all.len(), 11);
    let mut pour_boards = 0;
    for d in all {
        let name = d.file_name().unwrap().to_str().unwrap();
        let brd = std::fs::read_to_string(d.join(format!("{name}.brd"))).unwrap();
        let mut signal = None;
        let mut polygons = 0;
        let mut vias = 0;
        // The saved XML writes each tag on one line, as in library_pads().
        for line in brd.lines().map(str::trim) {
            if line.starts_with("<signal ") {
                signal = attr(line, "name");
            } else if line.starts_with("</signal>") {
                signal = None;
            } else if line.starts_with("<contactref ") {
                panic!("{name}: new pad association needs a thermal evidence audit");
            } else if line.starts_with("<via ") {
                vias += 1;
                let (net, x, y) = if vias == 1 {
                    ("SIG", 24.0, 12.0)
                } else {
                    ("B1", 45.0, 14.0)
                };
                assert_eq!(signal, Some(net), "{name}: via net");
                assert!(close(num_attr(line, "x").unwrap(), x), "{name}");
                assert!(close(num_attr(line, "y").unwrap(), y), "{name}");
            } else if line.starts_with("<polygon ") {
                polygons += 1;
                assert_eq!(signal, Some("GND"), "{name}");
                for (key, want) in [("layer", "1"), ("pour", "solid"), ("thermals", "yes")] {
                    assert_eq!(attr(line, key), Some(want), "{name}: {key}");
                }
                for (key, want) in [("width", 0.2), ("isolate", 0.5), ("spacing", 1.27)] {
                    assert!(close(num_attr(line, key).unwrap(), want), "{name}: {key}");
                }
            }
        }
        let has_pour = matches!(
            name,
            "f06-polygon"
                | "f08-4layer"
                | "f09-blind-buried"
                | "f10-custom-part"
                | "f11-schematic"
                | "f12-design-rules"
        );
        assert_eq!(polygons, usize::from(has_pour), "{name}: saved pours");
        if !has_pour {
            continue;
        }
        pour_boards += 1;
        assert_eq!(
            vias,
            if matches!(name, "f06-polygon" | "f08-4layer") {
                1
            } else {
                2
            },
            "{name}: via count"
        );
        let r = Eagle.read(brd.as_bytes()).unwrap();
        // Even without net associations, every pad is physically outside the pour.
        // A circumscribed circle bounds each rotated pad conservatively.
        for item in &r.board.copper {
            if let CopperItem::Pad {
                at, size_x, size_y, ..
            } = item
            {
                let radius = size_x.hypot(*size_y) / 2.0;
                assert!(
                    at.x + radius < 28.0
                        || at.x - radius > 40.0
                        || at.y + radius < 16.0
                        || at.y - radius > 26.0,
                    "{name}: pad overlaps pour; audit thermal evidence again"
                );
            } else {
                assert!(
                    !matches!(item, CopperItem::PolygonPad { .. }),
                    "{name}: new pad shape"
                );
            }
        }
        // Changing only pour style exercises disclosure, not measured hatch geometry.
        let hatch_xml = brd.replace("pour=\"solid\"", "pour=\"hatch\"");
        let hatch = Eagle.read(hatch_xml.as_bytes()).unwrap();
        assert!(
            hatch
                .notes
                .iter()
                .any(|n| n.message.contains("hatch rendered solid")),
            "{name}"
        );
        assert!(
            !hatch
                .notes
                .iter()
                .any(|n| n.message.contains("thermal reliefs")),
            "{name}"
        );
        let regions = |r: &ReadOutcome| {
            r.board
                .copper
                .iter()
                .filter_map(|item| match item {
                    CopperItem::Region { contour, holes, .. } => {
                        Some(area(contour) - holes.iter().map(area).sum::<f64>())
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(regions(&hatch), regions(&r), "{name}: solid fallback");
    }
    assert_eq!(pour_boards, 6);
}
