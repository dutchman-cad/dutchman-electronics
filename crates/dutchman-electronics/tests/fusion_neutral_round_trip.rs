//! Every CC0 Fusion board goes through `board_neutral::convert`, both writers, and back through
//! our KiCad and Circuit JSON readers. What comes back is compared with the board's
//! expected.json; what does not come back must have an encode note at its own path. The totals
//! are fixed below, so content that stops coming back fails even when a note names it.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(all(feature = "eagle", feature = "kicad", feature = "tscircuit"))]

use board_model::{Board, Contour, CopperItem, Hole, InputFormat, Segment, Side};
use dutchman_board_core::{Budget, Note, Stage};
use dutchman_board_model::{Document, NetRef, Plating};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const TOL: f64 = 0.001;
/// The saved pads are 0.015 to 0.13 mm across, so they need a finer comparison.
const PAD_TOL: f64 = 0.00001;
/// Fusion saved every library length as the scripted number times this (docs/eagle/fusion.md).
const SAVED_SCALE: f64 = 0.0254;
/// These exports save 0.035 mm for copper layer 15, not the 0.0175 mm of the design table
/// (docs/eagle/fusion.md), so their thickness is 1.5225 mm and not 1.505 mm.
const FOUR_LAYER: [&str; 6] = [
    "f08-4layer",
    "f09-blind-buried",
    "f10-custom-part",
    "f11-schematic",
    "f12-design-rules",
    "f13-via-rings",
];

/// Feature, how many came back, and how many were left out with a note, over all boards.
type Totals = [(&'static str, usize, usize)];

const KICAD: &Totals = &[
    ("nets on copper", 10, 11),
    ("outlines", 12, 0),
    ("packages", 0, 48),
    ("pads", 65, 34),
    ("placements", 48, 0),
    ("plated drills", 10, 6),
    ("pours", 0, 6),
    ("thickness", 12, 0),
    ("tracks", 30, 0),
    ("unplated holes", 5, 3),
    ("values", 48, 0),
    ("vias", 0, 20),
];

const TSCIRCUIT: &Totals = &[
    ("nets on copper", 10, 11),
    ("outlines", 0, 12),
    ("packages", 0, 48),
    ("pads", 63, 36),
    ("placements", 48, 0),
    ("plated drills", 8, 8),
    ("pours", 6, 0),
    ("tracks", 30, 0),
    ("unplated holes", 0, 8),
    ("values", 0, 48),
    ("vias", 0, 20),
];

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= TOL
}

fn close_deg(a: f64, b: f64) -> bool {
    let d = (a - b).rem_euclid(360.0);
    d.min(360.0 - d) <= TOL
}

fn num(v: &Value, key: &str) -> f64 {
    v[key].as_f64().unwrap()
}

fn items<'a>(v: &'a Value, pointer: &str) -> &'a [Value] {
    v.pointer(pointer).unwrap().as_array().unwrap()
}

/// What came back and what was left out with a note, per feature.
struct Ledger {
    board: String,
    paths: BTreeSet<String>,
    totals: BTreeMap<&'static str, (usize, usize)>,
    problems: Vec<String>,
}

impl Ledger {
    fn new(target: &str, board: &str, notes: &[Note]) -> Ledger {
        Ledger {
            board: format!("{target} {board}"),
            paths: notes
                .iter()
                .filter(|n| n.stage == Stage::Encode && n.code == "target.feature_dropped")
                .flat_map(|n| n.field_paths.iter().cloned())
                .collect(),
            totals: BTreeMap::new(),
            problems: Vec::new(),
        }
    }
    fn problem(&mut self, text: String) {
        self.problems.push(format!("{}: {text}", self.board));
    }
    fn count(&mut self, feature: &'static str, back: usize, noted: usize) {
        let total = self.totals.entry(feature).or_default();
        total.0 += back;
        total.1 += noted;
    }
    /// Counts one item as read back, or as lost with a note at `path`.
    fn item(&mut self, feature: &'static str, back: bool, path: &str) {
        if back {
            self.count(feature, 1, 0);
        } else if self.paths.contains(path) {
            self.count(feature, 0, 1);
        } else {
            self.problem(format!("{feature}: lost without a note at {path}"));
        }
    }
    fn must(&mut self, ok: bool, what: &str) {
        if !ok {
            self.problem(what.to_string());
        }
    }
    fn noted(&mut self, path: &str) {
        let found = self.paths.contains(path);
        self.must(found, &format!("no note at {path}"));
    }
}

fn points(c: &Contour) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    for s in &c.segments {
        match s {
            Segment::Line { from, .. } => out.push((from.x, from.y)),
            Segment::Arc {
                center,
                radius,
                start_deg,
                ..
            } => {
                let sweep = s.sweep_deg().unwrap();
                for i in 0..20_000 {
                    let a = (start_deg + sweep * f64::from(i) / 20_000.0).to_radians();
                    out.push((center.x + radius * a.cos(), center.y + radius * a.sin()));
                }
            }
        }
    }
    out
}

fn area(c: &Contour) -> f64 {
    let p = points(c);
    let twice: f64 = (0..p.len())
        .map(|i| {
            let ((x1, y1), (x2, y2)) = (p[i], p[(i + 1) % p.len()]);
            x1 * y2 - x2 * y1
        })
        .sum();
    twice.abs() / 2.0
}

/// Left, bottom, right, and top.
fn bounds(c: &Contour) -> [f64; 4] {
    points(c).iter().fold(
        [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ],
        |b, (x, y)| [b[0].min(*x), b[1].min(*y), b[2].max(*x), b[3].max(*y)],
    )
}

fn outline_matches(board: &Board, expected: &Value) -> bool {
    let want = &expected["board"];
    let outer = &board.outline.outer;
    let [left, bottom, right, top] = bounds(outer);
    let net = area(outer) - board.outline.cutouts.iter().map(area).sum::<f64>();
    let arcs = items(want, "/arcs").iter().all(|a| {
        outer.segments.iter().any(|s| match s {
            Segment::Arc {
                center,
                radius,
                start_deg,
                end_deg,
                ..
            } => {
                let ends = (num(a, "start_deg"), num(a, "end_deg"));
                close(center.x, num(a, "cx"))
                    && close(center.y, num(a, "cy"))
                    && close(*radius, num(a, "r"))
                    && (close_deg(*start_deg, ends.0) && close_deg(*end_deg, ends.1)
                        || close_deg(*start_deg, ends.1) && close_deg(*end_deg, ends.0))
            }
            Segment::Line { .. } => false,
        })
    });
    let cutouts = items(want, "/cutouts");
    let round = cutouts.iter().all(|c| {
        board.outline.cutouts.iter().any(|got| {
            got.segments.iter().all(|s| match s {
                Segment::Arc { center, radius, .. } => {
                    close(center.x, num(c, "cx"))
                        && close(center.y, num(c, "cy"))
                        && close(radius * 2.0, num(c, "diameter"))
                }
                Segment::Line { .. } => false,
            })
        })
    });
    close(left, 0.0)
        && close(bottom, 0.0)
        && close(right, num(want, "width"))
        && close(top, num(want, "height"))
        && close(net, num(want, "area_mm2"))
        && arcs
        && round
        && board.outline.cutouts.len() == cutouts.len()
}

/// Pads of each package in lib/fixtures.scr: x, y, width, height, and drill as scripted. A long
/// pad is twice its diameter long.
fn package(name: &str) -> &'static [(f64, f64, f64, f64, Option<f64>)] {
    match name {
        "R0603" => &[
            (-0.825, 0.0, 0.8, 0.95, None),
            (0.825, 0.0, 0.8, 0.95, None),
        ],
        "TH2" => &[
            (0.0, 0.0, 1.6, 1.6, Some(0.9)),
            (5.08, 0.0, 4.8, 2.4, Some(0.9)),
        ],
        "FIXT3" => &[
            (-0.95, -1.0, 0.6, 1.0, None),
            (0.95, -1.0, 0.6, 1.0, None),
            (0.0, 1.0, 0.6, 1.0, None),
        ],
        other => panic!("package {other} has no scripted pads here"),
    }
}

/// A read-back pad: center, board-axis width and height, round drill, plating, and owner.
struct Pad {
    at: (f64, f64),
    size: (f64, f64),
    drill: Option<f64>,
    plated: bool,
    owner: String,
}

fn pads(board: &Board) -> Vec<Pad> {
    board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Pad {
                at,
                size_x,
                size_y,
                rotation_deg,
                hole,
                plated,
                owner,
                ..
            } => {
                let (s, c) = rotation_deg.to_radians().sin_cos();
                let (s, c) = (s.abs(), c.abs());
                Some(Pad {
                    at: (at.x, at.y),
                    size: (c * size_x + s * size_y, s * size_x + c * size_y),
                    drill: match hole {
                        Some(Hole::Round { diameter }) => Some(*diameter),
                        None => None,
                        other => panic!("unexpected hole {other:?}"),
                    },
                    plated: *plated && hole.is_some(),
                    owner: owner.clone().unwrap_or_default(),
                })
            }
            CopperItem::PolygonPad { .. } => panic!("these boards have no custom pads"),
            _ => None,
        })
        .collect()
}

/// Where a writer reports the losses of one object. The two writers build paths differently.
struct Paths {
    pad: fn(&str, &str) -> String,
    value: fn(&str) -> String,
    pour: fn(&str) -> String,
    pour_net: fn(&str) -> String,
}

const KICAD_PATHS: Paths = Paths {
    pad: |c, p| format!("/boards/board/components/{c}/pads/{p}"),
    value: |_| "/boards/board/components".into(),
    pour: |_| "/boards/board/copper_regions".into(),
    pour_net: |_| "/boards/board/copper_regions".into(),
};

const TSCIRCUIT_PATHS: Paths = Paths {
    pad: |c, p| format!("board/{c}/pads/{p}"),
    value: |c| format!("board/{c}/value"),
    pour: |id| format!("/boards/board/copper_regions/{id}"),
    pour_net: |id| format!("/boards/board/copper_regions/{id}/net"),
};

/// Placements, pads, drills, vias, pours, tracks, and nets: the same comparison for both targets.
fn compare(ledger: &mut Ledger, doc: &Document, got: &Board, expected: &Value, paths: &Paths) {
    let neutral = &doc.boards["board"];
    let got_pads = pads(got);
    let mut pads_back = 0;

    let parts = items(expected, "/parts/list");
    for part in parts {
        let name = part["ref"].as_str().unwrap();
        let (cid, component) = neutral
            .components
            .iter()
            .find(|(_, c)| c.designator == name)
            .unwrap();
        let found: Vec<_> = got
            .components
            .iter()
            .filter(|c| c.designator == name)
            .collect();
        ledger.must(found.len() == 1, &format!("{name} is not placed once"));
        let Some(found) = found.first() else { continue };
        let side = if part["side"] == "top" {
            Side::Top
        } else {
            Side::Bottom
        };
        let placed = close(found.at.x, num(part, "x"))
            && close(found.at.y, num(part, "y"))
            && close_deg(found.rotation_deg, num(part, "rot"))
            && found.side == side;
        // Both writers' documents say they write placements, so no note can excuse one.
        ledger.must(placed, &format!("{name} moved"));
        ledger.count("placements", usize::from(placed), 0);
        let same_value = part["value"].as_str() == Some(found.comment.as_str());
        ledger.item("values", same_value, &(paths.value)(cid));
        let same_package = part["package"].as_str() == Some(found.footprint.as_str());
        ledger.item("packages", same_package, "/boards/board/footprints");

        let footprint = &neutral.footprints[&component.footprint];
        let scripted = package(part["package"].as_str().unwrap());
        assert_eq!(footprint.pads.len(), scripted.len(), "{name}");
        let turn = num(part, "rot").to_radians();
        for (x, y, w, h, drill) in scripted {
            let (x, y) = (x * SAVED_SCALE, y * SAVED_SCALE);
            let y = if side == Side::Bottom { -y } else { y };
            let at = (
                num(part, "x") + turn.cos() * x - turn.sin() * y,
                num(part, "y") + turn.sin() * x + turn.cos() * y,
            );
            let near = |p: (f64, f64)| (p.0 - at.0).hypot(p.1 - at.1) <= PAD_TOL;
            // The scripted position picks the neutral pad, whose ID names the note's path.
            let (pid, _) = footprint
                .pads
                .iter()
                .find(|(_, p)| {
                    let p = component.placement.apply_point(p.position);
                    near((p.x, p.y))
                })
                .unwrap_or_else(|| panic!("{name}: no neutral pad at {at:?}"));
            let (s, c) = (turn.sin().abs(), turn.cos().abs());
            let size = ((c * w + s * h) * SAVED_SCALE, (s * w + c * h) * SAVED_SCALE);
            let drill = drill.map(|d| d * SAVED_SCALE);
            let back = got_pads.iter().any(|g| {
                near(g.at)
                    && g.owner == name
                    && (g.size.0 - size.0).abs() <= PAD_TOL
                    && (g.size.1 - size.1).abs() <= PAD_TOL
                    && g.plated == drill.is_some()
                    && match (g.drill, drill) {
                        (Some(a), Some(b)) => (a - b).abs() <= PAD_TOL,
                        (None, None) => true,
                        _ => false,
                    }
            });
            pads_back += usize::from(back);
            let path = (paths.pad)(cid, pid);
            ledger.item("pads", back, &path);
            if drill.is_some() {
                ledger.item("plated drills", back, &path);
            }
        }
    }

    // A board hole has no owner, so the converter gives it a carrier component and a note.
    let holes = items(expected, "/holes/unplated/diameters");
    let mut carriers = 0;
    for (cid, component) in &neutral.components {
        if !component.designator.starts_with("loose-pad-") {
            continue;
        }
        carriers += 1;
        for (pid, pad) in &neutral.footprints[&component.footprint].pads {
            assert!(pad.drills.iter().all(|d| d.plating == Plating::Unplated));
            let at = component.placement.apply_point(pad.position);
            let back = got_pads.iter().any(|g| {
                close(g.at.0, at.x)
                    && close(g.at.1, at.y)
                    && !g.plated
                    && g.drill
                        .is_some_and(|d| holes.iter().any(|h| close(d, h.as_f64().unwrap())))
            });
            pads_back += usize::from(back);
            ledger.item("unplated holes", back, &(paths.pad)(cid, pid));
        }
    }
    assert_eq!(carriers, holes.len());
    ledger.must(
        got.components.len() == parts.len() + carriers,
        "unexpected components came back",
    );
    ledger.must(
        got_pads.len() == pads_back,
        "a pad came back with other numbers",
    );

    let mut vias_back = 0;
    let vias = items(expected, "/vias/list");
    assert_eq!(neutral.vias.len(), vias.len());
    for (id, via) in &neutral.vias {
        let want = vias
            .iter()
            .find(|v| close(num(v, "x"), via.position.x) && close(num(v, "y"), via.position.y))
            .unwrap();
        let back = got.copper.iter().any(|c| {
            matches!(c, CopperItem::Via { at, drill, .. }
                if close(at.x, num(want, "x")) && close(at.y, num(want, "y"))
                    && close(*drill, num(want, "drill")))
        });
        vias_back += usize::from(back);
        ledger.item("vias", back, &format!("/boards/board/vias/{id}"));
    }
    let got_vias = got
        .copper
        .iter()
        .filter(|c| matches!(c, CopperItem::Via { .. }))
        .count();
    ledger.must(got_vias == vias_back, "a via came back with other numbers");

    let regions: Vec<_> = got
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Region { layer, contour, .. } => Some((*layer, contour)),
            _ => None,
        })
        .collect();
    let pours = items(expected, "/polygons/list");
    assert_eq!(neutral.copper_regions.len(), pours.len());
    for (id, pour) in neutral.copper_regions.keys().zip(pours) {
        let corners = items(pour, "/outline");
        let axis = |i: usize| corners.iter().map(move |c| c[i].as_f64().unwrap());
        let want = [
            axis(0).fold(f64::INFINITY, f64::min),
            axis(1).fold(f64::INFINITY, f64::min),
            axis(0).fold(f64::NEG_INFINITY, f64::max),
            axis(1).fold(f64::NEG_INFINITY, f64::max),
        ];
        assert_eq!(pour["layer"], "Top");
        let back = regions.iter().any(|(layer, contour)| {
            got.layers[*layer].side == Some(Side::Top)
                && bounds(contour).iter().zip(want).all(|(a, b)| close(*a, b))
        });
        ledger.item("pours", back, &(paths.pour)(id));
    }
    ledger.must(
        regions.is_empty() || regions.len() == pours.len(),
        "unexpected pours came back",
    );

    // Tracks: length per side and every width. Arcs may come back as chords.
    let mut lengths: BTreeMap<&str, f64> = BTreeMap::new();
    let mut widths = BTreeSet::new();
    for c in &got.copper {
        let (layer, length, width, net) = match c {
            CopperItem::Track {
                layer,
                from,
                to,
                width,
                net,
            } => (*layer, (to.x - from.x).hypot(to.y - from.y), *width, net),
            CopperItem::TrackArc {
                layer,
                radius,
                start_deg,
                end_deg,
                width,
                net,
                ..
            } => (
                *layer,
                radius * (end_deg - start_deg).rem_euclid(360.0).to_radians(),
                *width,
                net,
            ),
            _ => continue,
        };
        let side = match got.layers[layer].side {
            Some(Side::Top) => "Top",
            Some(Side::Bottom) => "Bottom",
            None => panic!("a track on an inner layer"),
        };
        *lengths.entry(side).or_default() += length;
        widths.insert((width * 1000.0).round() as i64);
        ledger.must(net.as_deref() == Some("SIG"), "a track lost its net");
    }
    let tracks = &expected["tracks"];
    let want = tracks["length_by_layer"].as_object().unwrap();
    let same_lengths = want.len() == lengths.len()
        && want.iter().all(|(k, v)| {
            lengths
                .get(k.as_str())
                .is_some_and(|l| close(*l, v.as_f64().unwrap()))
        });
    let want_widths: BTreeSet<_> = items(tracks, "/width_classes")
        .iter()
        .map(|w| (w.as_f64().unwrap() * 1000.0).round() as i64)
        .collect();
    let count = tracks["count"].as_u64().unwrap() as usize;
    assert_eq!(neutral.routes.len(), count);
    let same_tracks = same_lengths && widths == want_widths;
    ledger.must(same_tracks, "track lengths or widths changed");
    ledger.count("tracks", if same_tracks { count } else { 0 }, 0);

    // A net comes back when read-back copper carries its name. Otherwise the via or pour that
    // was its only named copper has the note.
    let carried: BTreeSet<&str> = got.copper.iter().filter_map(CopperItem::net).collect();
    let names = items(expected, "/nets/names");
    for name in names {
        let name = name.as_str().unwrap();
        let on =
            |net: &NetRef| matches!(net, NetRef::Net { id } if neutral.nets[id].net_name == name);
        let path = neutral
            .vias
            .iter()
            .find(|(_, v)| on(&v.net))
            .map(|(id, _)| format!("/boards/board/vias/{id}"))
            .or_else(|| {
                neutral
                    .copper_regions
                    .iter()
                    .find(|(_, r)| on(&r.net))
                    .map(|(id, _)| (paths.pour_net)(id))
            })
            .unwrap_or_default();
        ledger.item("nets on copper", carried.contains(name), &path);
    }
    ledger.must(
        carried
            .iter()
            .all(|n| names.iter().any(|w| w.as_str() == Some(*n))),
        "copper came back on an unknown net",
    );
}

struct Fixture {
    name: String,
    expected: Value,
    doc: Document,
}

fn fixtures() -> Vec<Fixture> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../eagle-brd/tests/boards/fusion");
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(root)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir() && !p.ends_with("lib"))
        .collect();
    dirs.sort();
    assert_eq!(dirs.len(), 12, "a new board needs new totals");
    dirs.iter()
        .map(|dir| {
            let name = dir.file_name().unwrap().to_str().unwrap().to_string();
            let expected =
                serde_json::from_slice(&std::fs::read(dir.join("expected.json")).unwrap()).unwrap();
            let source = eagle_brd::Eagle
                .read(&std::fs::read(dir.join(format!("{name}.brd"))).unwrap())
                .unwrap();
            let doc = board_neutral::convert(&source.board, &source.notes).unwrap();
            // The reader's own losses stay attached, apart from the encode losses.
            let decode = doc.notes.iter().filter(|n| n.stage == Stage::Decode);
            assert_eq!(decode.count(), source.notes.len(), "{name}");
            Fixture {
                name,
                expected,
                doc,
            }
        })
        .collect()
}

/// Whether a neutral field holds anything a writer could lose.
fn has_content(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => o.values().any(has_content),
        _ => true,
    }
}

fn finish(ledgers: Vec<Ledger>, want: &Totals) {
    let mut totals: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    let mut problems = Vec::new();
    for ledger in ledgers {
        for (feature, (back, noted)) in ledger.totals {
            let total = totals.entry(feature).or_default();
            total.0 += back;
            total.1 += noted;
        }
        problems.extend(ledger.problems);
    }
    println!("{totals:#?}");
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    let want: BTreeMap<_, _> = want.iter().map(|(f, a, b)| (*f, (*a, *b))).collect();
    assert_eq!(totals, want, "read back, and left out with a note");
}

#[test]
fn fusion_boards_through_kicad() {
    let budget = Budget::default();
    let mut ledgers = Vec::new();
    for Fixture {
        name,
        expected,
        doc,
    } in fixtures()
    {
        let written = dutchman_board_format_kicad::encode(&doc, &budget, false).unwrap();
        let got = kicad_pcb::read_with(&written.bytes, &Default::default())
            .unwrap()
            .board;
        let mut ledger = Ledger::new("KiCad", &name, &written.notes);

        let same_outline = outline_matches(&got, &expected);
        ledger.must(same_outline, "the outline changed");
        ledger.count("outlines", usize::from(same_outline), 0);
        let thickness = if FOUR_LAYER.contains(&name.as_str()) {
            1.5225
        } else {
            num(&expected["stack"], "total_thickness_mm")
        };
        let same_thickness = got.thickness.is_some_and(|t| close(t, thickness));
        ledger.must(same_thickness, "the thickness changed");
        ledger.count("thickness", usize::from(same_thickness), 0);

        compare(&mut ledger, &doc, &got, &expected, &KICAD_PATHS);

        // Everything else is reported per board field.
        let board = serde_json::to_value(&doc.boards["board"]).unwrap();
        for (key, value) in board.as_object().unwrap() {
            if has_content(value) && !matches!(key.as_str(), "boundary" | "routes" | "vias") {
                ledger.noted(&format!("/boards/board/{key}"));
            }
        }
        ledgers.push(ledger);
    }
    finish(ledgers, KICAD);
}

/// Every Fusion board has a rounded corner, and the Circuit JSON writer writes straight outlines
/// only. It leaves out the whole `pcb_board` element with a note, and our reader refuses a file
/// without one. To measure the rest, this test adds a plain 50 x 30 mm board element of its own,
/// so nothing here says that an outline or a thickness reaches Circuit JSON.
#[test]
fn fusion_boards_through_circuit_json() {
    let budget = Budget::default();
    let mut ledgers = Vec::new();
    for Fixture {
        name,
        expected,
        doc,
    } in fixtures()
    {
        let written = dutchman_board_format_tscircuit::encode(&doc, &budget, false).unwrap();
        // The writer returns the document's notes first, then its own.
        let own = &written.notes[doc.notes.len()..];
        let mut ledger = Ledger::new("Circuit JSON", &name, own);

        let refusal = tscircuit_json::CircuitJson.read(&written.bytes);
        assert!(
            matches!(&refusal, Err(board_model::ReadError::Invalid(m)) if m == "no pcb_board element"),
            "{name}: the written file now reads; compare its outline and thickness here"
        );
        ledger.item("outlines", false, "/boards/board/boundary");
        // A known gap in the writer: the thickness goes with the outline, and no note says so.
        assert!(doc.boards["board"]
            .stackup
            .as_ref()
            .unwrap()
            .nominal_thickness
            .is_some());
        assert!(
            !ledger
                .paths
                .iter()
                .any(|p| p == "/boards/board/stackup" || p.ends_with("/nominal_thickness")),
            "{name}: the thickness now has a note; count it as noted"
        );

        let mut elements: Vec<Value> = serde_json::from_slice(&written.bytes).unwrap();
        let traces = elements.iter().filter(|e| e["type"] == "pcb_trace").count();
        assert_eq!(
            traces as u64,
            expected["tracks"]["count"].as_u64().unwrap(),
            "{name}"
        );
        elements.push(json!({
            "type": "pcb_board", "pcb_board_id": "stand-in", "num_layers": 2,
            "center": {"x": 25, "y": 15}, "width": 50, "height": 30, "thickness": 1.6
        }));
        let got = tscircuit_json::CircuitJson
            .read(&serde_json::to_vec(&elements).unwrap())
            .unwrap()
            .board;
        compare(&mut ledger, &doc, &got, &expected, &TSCIRCUIT_PATHS);

        // The one curved track is written as chords, and a note gives the error bound.
        let chords: Vec<_> = own
            .iter()
            .filter(|n| n.code == "geometry.approximated")
            .collect();
        assert_eq!(chords.len(), usize::from(traces > 0), "{name}");
        assert!(chords
            .iter()
            .all(|n| n.error_bound.is_some_and(|e| e <= TOL)));

        // Everything else is reported per object.
        let board = &doc.boards["board"];
        ledger.noted("/boards/board/layers");
        if !board.stackup.as_ref().unwrap().strata.is_empty() {
            ledger.noted("/boards/board/stackup/strata");
        }
        for id in board.graphics.keys() {
            ledger.noted(&format!("/boards/board/graphics/{id}"));
        }
        for id in board.texts.keys() {
            let path = format!("/boards/board/texts/{id}");
            let found =
                ledger.paths.contains(&path) || ledger.paths.contains(&format!("{path}/font"));
            ledger.must(found, &format!("no note at {path}"));
        }
        ledgers.push(ledger);
    }
    finish(ledgers, TSCIRCUIT);
}
