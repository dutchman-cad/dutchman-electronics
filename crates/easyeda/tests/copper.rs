//! Copper (tracks, pads, vias), against numbers measured from the Gerber and drill files the
//! boards' makers published (see each board's README.txt for the files and their SHA-256).
//! Gerber coordinates are millimeters from the file's origin, Y up. Tolerance 0.001 mm.

use board_model::{CopperItem, Hole, InputFormat, PadShape, Point, ReadOutcome, Severity};
use easyeda::EasyEda;

const TOLERANCE: f64 = 0.001;

fn read(name: &str) -> ReadOutcome {
    let path = format!(
        "{}/tests/boards/{name}/{name}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    EasyEda.read(&bytes).unwrap()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= TOLERANCE
}

fn at(p: &Point, x: f64, y: f64) -> bool {
    near(p.x, x) && near(p.y, y)
}

fn has_note(out: &ReadOutcome, severity: Severity, text: &str) -> bool {
    out.notes
        .iter()
        .any(|n| n.severity == severity && n.message.contains(text))
}

struct PadView<'a> {
    net: &'a Option<String>,
    layer: usize,
    at: Point,
    shape: PadShape,
    // Extent along x and y after the pad's turn (the turns here are right angles).
    width: f64,
    height: f64,
    hole: Option<Hole>,
    plated: bool,
}

fn pads(out: &ReadOutcome) -> Vec<PadView<'_>> {
    out.board
        .copper
        .iter()
        .filter_map(|item| match item {
            CopperItem::Pad {
                net,
                layer,
                at,
                shape,
                size_x,
                size_y,
                rotation_deg,
                hole,
                plated,
                ..
            } => {
                let quarter = (rotation_deg / 90.0).round() as i64;
                let (width, height) = if quarter % 2 == 0 {
                    (*size_x, *size_y)
                } else {
                    (*size_y, *size_x)
                };
                Some(PadView {
                    net,
                    layer: *layer,
                    at: *at,
                    shape: *shape,
                    width,
                    height,
                    hole: *hole,
                    plated: *plated,
                })
            }
            _ => None,
        })
        .collect()
}

fn tracks(out: &ReadOutcome) -> Vec<(usize, Point, Point, f64, Option<&str>)> {
    out.board
        .copper
        .iter()
        .filter_map(|item| match item {
            CopperItem::Track {
                layer,
                from,
                to,
                width,
                net,
            } => Some((*layer, *from, *to, *width, net.as_deref())),
            _ => None,
        })
        .collect()
}

fn vias(out: &ReadOutcome) -> Vec<(Point, f64, f64, Option<&str>)> {
    out.board
        .copper
        .iter()
        .filter_map(|item| match item {
            CopperItem::Via {
                at,
                diameter,
                drill,
                net,
                layers,
                ..
            } => {
                assert_eq!(*layers, None);
                Some((*at, *diameter, *drill, net.as_deref()))
            }
            _ => None,
        })
        .collect()
}

fn hole_diameter(hole: Option<Hole>) -> f64 {
    match hole {
        Some(Hole::Round { diameter }) => diameter,
        other => panic!("not a round hole: {other:?}"),
    }
}

#[test]
fn the_board_has_two_copper_layers() {
    let out = read("scsi-terminator");
    let names: Vec<&str> = out.board.layers.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["TopLayer", "BottomLayer"]);
}

#[test]
fn scsi_tracks_are_the_gerber_draws() {
    let out = read("scsi-terminator");
    let t = tracks(&out);
    // Gerber_TopLayer.GTL has 239 draws of the copper aperture sizes 0.15 mm (99) and
    // 0.4 mm (140), and Gerber_BottomLayer.GBL has none: 43 tracks of 239 pieces on top.
    assert_eq!(t.len(), 239);
    assert!(t.iter().all(|(layer, ..)| *layer == 0));
    assert_eq!(t.iter().filter(|x| near(x.3, 0.15)).count(), 99);
    assert_eq!(t.iter().filter(|x| near(x.3, 0.4)).count(), 140);
    // First draw of the first track: (66.167, 3.81) to (66.167, 5.207), net SIGNAL.
    assert!(t.iter().any(|(_, a, b, w, net)| at(a, 66.167, 3.81)
        && at(b, 66.167, 5.207)
        && near(*w, 0.15)
        && *net == Some("SIGNAL")));
    // A 0.4 mm draw on net ISO_GND: (50.927, 8.636) to (48.387, 8.636), and its neighbor
    // (53.467, 8.636) to (50.927, 8.636).
    for (x0, x1) in [(50.927, 48.387), (53.467, 50.927)] {
        assert!(t.iter().any(|(_, a, b, w, net)| at(a, x0, 8.636)
            && at(b, x1, 8.636)
            && near(*w, 0.4)
            && *net == Some("ISO_GND")));
    }
    // A bent track keeps its piece order: (43.307, 3.81), (43.307, 5.207), (44.577, 6.477).
    assert!(t
        .iter()
        .any(|(_, a, b, ..)| at(a, 43.307, 5.207) && at(b, 44.577, 6.477)));
}

#[test]
fn scsi_pads_are_the_gerber_flashes_and_drill_holes() {
    let out = read("scsi-terminator");
    let p = pads(&out);
    // Gerber_Drill_PTH.DRL: 24 holes of 0.800 mm and 50 of 0.915 mm, 74 in all. The top copper
    // has 72 flashes (3 square 1.6 mm, 21 round 1.6 mm, 48 round 1.651 mm) and 2 more pads
    // drawn another way (one oval, one square of 1.651 mm).
    assert_eq!(p.len(), 74);
    assert!(p
        .iter()
        .all(|x| x.plated && x.hole.is_some() && x.layer == 0));
    let small = p
        .iter()
        .filter(|x| near(hole_diameter(x.hole), 0.8))
        .count();
    let large = p
        .iter()
        .filter(|x| near(hole_diameter(x.hole), 0.915))
        .count();
    assert_eq!((small, large), (24, 50));
    // Square 1.6 mm flash at (45.847, 3.81), (68.707, 3.81), and (22.987, 3.81).
    let squares: Vec<_> = p
        .iter()
        .filter(|x| x.shape == PadShape::Rectangle)
        .collect();
    assert_eq!(squares.len(), 4);
    for (x, y) in [(45.847, 3.81), (68.707, 3.81), (22.987, 3.81)] {
        let s = squares
            .iter()
            .find(|s| at(&s.at, x, y))
            .unwrap_or_else(|| panic!("no square pad at {x} {y}"));
        assert!(near(s.width, 1.6) && near(s.height, 1.6));
    }
    let first = squares.iter().find(|s| at(&s.at, 45.847, 3.81)).unwrap();
    assert_eq!(first.net.as_deref(), Some("ISO_GND"));
    // Round 1.6 mm flashes at (43.307, 3.81) and (40.767, 3.81); round 1.651 mm ones: 48.
    for (x, y) in [(43.307, 3.81), (40.767, 3.81), (20.447, 3.81)] {
        let r = p
            .iter()
            .find(|r| r.shape == PadShape::Round && at(&r.at, x, y))
            .unwrap_or_else(|| panic!("no round pad at {x} {y}"));
        assert!(near(r.width, 1.6) && near(r.height, 1.6));
    }
    let big_round = p
        .iter()
        .filter(|r| r.shape == PadShape::Round && near(r.width, 1.651))
        .count();
    assert_eq!(big_round, 48);
}

#[test]
fn scsi_oval_pad_is_the_gerber_stroke() {
    let out = read("scsi-terminator");
    let p = pads(&out);
    let ovals: Vec<_> = p.iter().filter(|x| x.shape == PadShape::Oval).collect();
    assert_eq!(ovals.len(), 1);
    // The Gerber strokes a 1.6 mm round aperture from (38.227, 11.12598) to (38.227, 11.22601):
    // an oval 1.6 mm wide and 1.70003 mm tall around (38.227, 11.176); net TERMPWR.
    let oval = ovals.first().unwrap();
    assert!(at(&oval.at, 38.227, 11.176), "{:?}", oval.at);
    assert!(near(oval.width, 1.6) && near(oval.height, 1.70003));
    assert_eq!(oval.net.as_deref(), Some("TERMPWR"));
}

#[test]
fn scsi_has_no_vias_and_says_what_it_leaves() {
    let out = read("scsi-terminator");
    assert!(vias(&out).is_empty());
    // 2 HOLE, 2 RECT, 8 TEXT and 16 TRACK on silkscreen layers are not copper; the part's own
    // text and silkscreen lines are not read either.
    assert!(has_note(&out, Severity::Dropped, "2 HOLE"));
    assert!(has_note(&out, Severity::Dropped, "inside parts"));
}

#[test]
fn bourns_vias_are_the_gerber_flashes_and_drill_holes() {
    let out = read("bourns-rc-filter");
    let v = vias(&out);
    assert_eq!(v.len(), 36);
    // Gerber_TopLayer.GTL flashes 0.5999 mm and 1.0 mm round apertures at the via centers;
    // Drill_PTH_Through.DRL has 32 holes of 0.301 mm and 4 of 1.0 mm that are vias.
    let small = v.iter().filter(|x| near(x.1, 0.5999)).count();
    let large = v.iter().filter(|x| near(x.1, 1.0)).count();
    assert_eq!((small, large), (32, 4));
    assert!(v
        .iter()
        .filter(|x| near(x.1, 0.5999))
        .all(|x| near(x.2, 0.3)));
    assert!(v.iter().filter(|x| near(x.1, 1.0)).all(|x| near(x.2, 1.0)));
    // A 0.5999 mm flash at (4.50113, -3.54355) on net GND, a 1.0 mm one at (2.54, -23.114).
    assert!(v
        .iter()
        .any(|x| at(&x.0, 4.50113, -3.54355) && near(x.1, 0.5999) && x.3 == Some("GND")));
    assert!(v
        .iter()
        .any(|x| at(&x.0, 2.54, -23.114) && near(x.1, 1.0) && x.3 == Some("GND")));
}

#[test]
fn bourns_tracks_are_the_gerber_draws() {
    let out = read("bourns-rc-filter");
    let t = tracks(&out);
    // Gerber_TopLayer.GTL has 97 draws of 0.127 mm that match the 33 top tracks; the bottom
    // layer has none of this width.
    assert_eq!(t.len(), 97);
    assert!(t.iter().all(|x| x.0 == 0 && near(x.3, 0.127)));
    // First track (net R15_2): (3.10261, -20.30755) to (3.10261, -20.24557).
    assert!(t.iter().any(|(_, a, b, _, net)| at(a, 3.10261, -20.30755)
        && at(b, 3.10261, -20.24557)
        && *net == Some("R15_2")));
    // Last track (net R1_1): (1.77063, -2.96037) to (1.56844, -2.96037).
    assert!(t.iter().any(|(_, a, b, _, net)| at(a, 1.77063, -2.96037)
        && at(b, 1.56844, -2.96037)
        && *net == Some("R1_1")));
}

#[test]
fn bourns_pads_are_the_gerber_regions_and_drill_holes() {
    let out = read("bourns-rc-filter");
    let p = pads(&out);
    // 48 surface pads on top (C0603 parts and 0.54 x 0.57 mm ones) and 20 through pads with
    // holes of 0.801 mm (Drill_PTH_Through.DRL: 20 of them).
    let surface: Vec<_> = p.iter().filter(|x| x.hole.is_none()).collect();
    let through: Vec<_> = p.iter().filter(|x| x.hole.is_some()).collect();
    assert_eq!((surface.len(), through.len()), (48, 20));
    assert!(surface
        .iter()
        .all(|x| x.layer == 0 && x.shape == PadShape::Rectangle));
    assert!(through
        .iter()
        .all(|x| x.plated && near(hole_diameter(x.hole), 0.8)));
    // Gerber regions on the top layer: 0.8 x 0.90002 mm around (4.50263, -2.52755) and
    // (3.10263, -2.52755); 0.54 x 0.56564 mm (turned a quarter) around (1.77063, -2.09472),
    // (1.77063, -4.63472), (5.83463, -2.96037), and (5.83463, -5.50038).
    let cases = [
        (4.50263, -2.52755, 0.8, 0.90002, "GND"),
        (3.10263, -2.52755, 0.8, 0.90002, "R2_1"),
        (1.77063, -2.09472, 0.54, 0.56564, "R2_1"),
        (1.77063, -4.63472, 0.54, 0.56564, "C2_1"),
        (5.83463, -2.96037, 0.54, 0.56563, "R2_2"),
        (5.83463, -5.50038, 0.54, 0.56563, "R4_2"),
    ];
    for (x, y, w, h, net) in cases {
        let s = surface
            .iter()
            .find(|s| at(&s.at, x, y))
            .unwrap_or_else(|| panic!("no pad at {x} {y}"));
        assert!(near(s.width, w) && near(s.height, h), "{x} {y}");
        assert_eq!(s.net.as_deref(), Some(net));
    }
}

#[test]
fn hitbox_reads_both_faces_and_counts_what_it_drops() {
    // No Gerber export of this board was published: only counts from the file itself.
    let out = read("hitbox-controller");
    let p = pads(&out);
    assert_eq!(p.iter().filter(|x| x.layer == 1).count(), 75);
    assert_eq!(
        p.iter()
            .filter(|x| x.layer == 0 && x.hole.is_some())
            .count(),
        16
    );
    assert_eq!(vias(&out).len(), 20);
    let t = tracks(&out);
    assert!(t.iter().any(|x| x.0 == 1));
    assert!(has_note(&out, Severity::Dropped, "17 HOLE"));
}

#[test]
fn damaged_copper_is_counted_not_a_crash() {
    let doc = br#"{"head":{"docType":"3","x":0,"y":0},"layers":[],"shape":[
        "TRACK~1~10~~0 0 100 0 100 100 0 100 0 0~o~0",
        "TRACK~1~1~N~0 0 10 nope~a~0",
        "TRACK~0~1~N~0 0 10 0~a~0",
        "VIA~1~1~x~N~1~a~0",
        "PAD~RECT~1~1~5~5~1~N~1~0~~45~a~0~~~Y",
        "PAD~POLYGON~1~1~5~5~1~N~1~0~~0~a~0~~~Y",
        "PAD~RECT~1~1~5~5~3~N~1~0~~0~a~0~~~Y",
        "PAD~RECT~1~1~5~5~11~N~1~1~~0~a~0~~?",
        "TRACK~1~1~N~5 5 5 5~a~0"
    ]}"#;
    let out = EasyEda.read(doc).unwrap();
    assert!(out.board.copper.is_empty());
    for text in [
        "TRACK object(s) on copper with a damaged",
        "VIA object(s) with a damaged number",
        "not a multiple of 90",
        "shape other than RECT",
        "layers other than the two outer copper layers",
        "plating field",
        "zero-length track",
    ] {
        assert!(has_note(&out, Severity::Dropped, text), "{text}");
    }
}
