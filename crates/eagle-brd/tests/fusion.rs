//! Fusion Electronics test boards: every folder under tests/boards/fusion/ holds a board
//! (<name>.brd, Fusion's own XML export), its README.txt with the CC0 line and an
//! expected.json. This test reads each board and measures the model against the file, per
//! feature, within 0.001 mm. Features the reader does not read yet are recorded in the X-of-Y
//! table (printed, and written to the target directory), not failed; features listed in
//! `MUST_PASS` fail the test when they fall short. Adding a design is copying its folder.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::indexing_slicing
)]

use board_model::{Contour, CopperItem, Hole, InputFormat, ReadOutcome, Segment, Side};
use eagle_brd::Eagle;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const TOL: f64 = 0.001;
const DECLARATION: &str = "Original test board made for Dutchman Electronics. \
Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/";

/// Features the reader reads in full on every design. A design that falls short on one of
/// these fails the test. Raise this list as the reader learns more; never lower it.
const MUST_PASS: &[&str] = &[
    "outline size",
    "outline arcs",
    "cut-outs",
    "copper layer count",
    "nets",
    "tracks",
    "track lengths",
    "track widths",
    "vias",
];

fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards/fusion")
}

fn designs() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir())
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
struct Scores(BTreeMap<&'static str, Score>);

impl Scores {
    fn add(&mut self, feature: &'static str, ok: bool) {
        let s = self.0.entry(feature).or_default();
        s.of += 1;
        s.got += usize::from(ok);
    }
    /// Counts `ok` of `of` items at once.
    fn add_many(&mut self, feature: &'static str, ok: usize, of: usize) {
        let s = self.0.entry(feature).or_default();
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
        CopperItem::Track { net, .. } | CopperItem::TrackArc { net, .. } => net.as_ref(),
        _ => None,
    }
}

fn measure(r: &ReadOutcome, e: &Value) -> Scores {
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

    // Parts.
    let parts = list(e, &["parts", "list"]);
    for p in parts {
        let name = p.get("ref").and_then(Value::as_str).unwrap_or("");
        let hit = board.components.iter().any(|c| {
            let side = match c.side {
                Side::Top => "top",
                _ => "bottom",
            };
            c.designator == name
                && close(c.at.x, f(p, "x"))
                && close(c.at.y, f(p, "y"))
                && close_deg(c.rotation_deg, f(p, "rot"))
                && p.get("side").and_then(Value::as_str) == Some(side)
                && p.get("package").and_then(Value::as_str) == Some(c.footprint.as_str())
                && p.get("value").and_then(Value::as_str) == Some(c.comment.as_str())
        });
        s.add("parts", hit);
    }

    // Nets (named by the copper that carries them).
    let nets: Vec<&String> = board.copper.iter().filter_map(net_of).collect();
    for n in list(e, &["nets", "names"]) {
        let name = n.as_str().unwrap_or("");
        s.add("nets", nets.iter().any(|x| x.as_str() == name));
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

    // Vias.
    for v in list(e, &["vias", "list"]) {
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
        let ring = board.copper.iter().any(|c| match c {
            CopperItem::Via { at, diameter, .. } => {
                close(at.x, f(v, "x"))
                    && close(at.y, f(v, "y"))
                    && close(*diameter, f(v, "diameter"))
            }
            _ => false,
        });
        s.add("via diameter", ring);
    }

    // Holes: unplated board holes and plated pad drills, as sorted diameter lists.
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
    for (key, got, feature) in [
        ("unplated", &mut unplated, "unplated holes"),
        ("plated_pad_drills", &mut plated, "plated pad drills"),
    ] {
        let mut want: Vec<f64> = list(e, &["holes", key, "diameters"])
            .iter()
            .map(|d| d.as_f64().unwrap_or(f64::NAN))
            .collect();
        want.sort_by(f64::total_cmp);
        got.sort_by(f64::total_cmp);
        let ok = want
            .iter()
            .enumerate()
            .filter(|(i, w)| got.get(*i).is_some_and(|g| close(*g, **w)))
            .count();
        let ok = if got.len() == want.len() { ok } else { 0 };
        s.add_many(feature, ok, want.len());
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

    // Schematic and rules are not in a .brd and not read.
    if e.get("schematic").is_some_and(|v| !v.is_null()) {
        s.add("schematic", false);
    }
    if e.get("rules").is_some_and(|v| !v.is_null()) {
        s.add("design rules", false);
    }
    s
}

#[test]
fn every_design_has_its_files_and_the_cc0_line() {
    let all = designs();
    assert!(
        !all.is_empty(),
        "no Fusion designs under {}",
        dir().display()
    );
    for d in all {
        let name = d.file_name().unwrap().to_str().unwrap().to_string();
        for file in [
            format!("{name}.brd"),
            format!("{name}.scr"),
            "expected.json".to_string(),
            "README.txt".to_string(),
        ] {
            assert!(d.join(&file).is_file(), "{name} lacks {file}");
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
        let scores = measure(&r, &expected);
        let mut row = Vec::new();
        for (feature, sc) in &scores.0 {
            row.push(format!("{feature} {} of {}", sc.got, sc.of));
            let total = table.entry(feature).or_default();
            total.got += sc.got;
            total.of += sc.of;
            if MUST_PASS.contains(feature) && sc.got != sc.of {
                failures.push(format!("{name}: {feature} {} of {}", sc.got, sc.of));
            }
        }
        lines.push(format!("{name}: {}", row.join(", ")));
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
    let target = Path::new(env!("CARGO_TARGET_TMPDIR")).join("fusion-table.txt");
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
