//! Standard bodies of the tall parts, on a synthetic board for each: the pads are written here,
//! in the part's own frame (y up), and the numbers checked are the nominal bodies the doc
//! comments in `src/standard/tall.rs` give.

#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

use std::collections::HashMap;
use std::path::Path;

use dutchman_electronics::overlay::Copper;
use dutchman_electronics::package::build;

/// A pad in the part's frame: center, size, and drill (0 for a surface pad).
struct Pad(f64, f64, f64, f64, f64);

/// A KiCad board with one part, which has these pads and no model. KiCad's y runs down.
fn board(reference: &str, pads: &[Pad]) -> String {
    let pads: String = pads
        .iter()
        .enumerate()
        .map(|(i, Pad(x, y, w, h, drill))| {
            let (kind, layers, drill) = if *drill > 0.0 {
                (
                    "thru_hole",
                    "\"*.Cu\" \"*.Mask\"",
                    format!("(drill {drill})"),
                )
            } else {
                ("smd", "\"F.Cu\" \"F.Mask\"", String::new())
            };
            format!(
                "(pad \"{}\" {kind} oval (at {x} {}) (size {w} {h}) {drill} (layers {layers}))",
                i + 1,
                -y
            )
        })
        .collect();
    format!(
        "(kicad_pcb (version 20240108) (generator \"test\")\n\
         (general (thickness 1.6))\n\
         (layers (0 \"F.Cu\" signal) (31 \"B.Cu\" signal) (44 \"Edge.Cuts\" user))\n\
         (footprint \"Test:Part\" (layer \"F.Cu\") (at 50 50)\n\
         (property \"Reference\" \"{reference}\" (at 0 0) (layer \"F.SilkS\"))\n{pads})\n\
         (gr_rect (start 0 0) (end 100 100) (layer \"Edge.Cuts\")))\n"
    )
}

/// The extent of the vertices of a STEP file: (min, max) per axis.
fn extent(text: &str) -> ([f64; 3], [f64; 3]) {
    let mut points = HashMap::new();
    let mut vertices = Vec::new();
    for line in text.lines() {
        let Some((id, body)) = line.strip_prefix('#').and_then(|l| l.split_once('=')) else {
            continue;
        };
        if body.starts_with("CARTESIAN_POINT") {
            let numbers: Vec<f64> = body
                .split(['(', ')', ','])
                .filter_map(|s| s.parse().ok())
                .collect();
            points.insert(id.to_string(), numbers);
        } else if body.starts_with("VERTEX_POINT") {
            if let Some(p) = body.split('#').nth(1) {
                vertices.push(p.trim_end_matches([')', ';']).to_string());
            }
        }
    }
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    for v in vertices {
        for (k, n) in points[&v].iter().take(3).enumerate() {
            lo[k] = lo[k].min(*n);
            hi[k] = hi[k].max(*n);
        }
    }
    (lo, hi)
}

/// Reads the board and returns the body's and the leads' extents and the notes.
#[allow(clippy::type_complexity)]
fn read(reference: &str, pads: &[Pad]) -> (Option<[([f64; 3], [f64; 3]); 2]>, Vec<String>) {
    let text = board(reference, pads);
    let package = build(
        Path::new("tall.kicad_pcb"),
        text.as_bytes(),
        &[],
        &[],
        Copper::default(),
    )
    .unwrap();
    let notes = package.manifest["notes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["message"].as_str().unwrap().to_string())
        .collect();
    let extent_of = |name: &str| {
        let part = package.manifest["parts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == name && p["model_source"] == "standard")?;
        let id = part["model"].as_str().unwrap();
        let model = package.manifest["models"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["id"] == id)
            .unwrap();
        let file = model["file"].as_str().unwrap();
        let (_, bytes) = package.files.iter().find(|(name, _)| name == file).unwrap();
        Some(extent(std::str::from_utf8(bytes).unwrap()))
    };
    let body = extent_of(reference);
    let leads = extent_of(&format!("{reference} leads"));
    (body.zip(leads).map(|(b, l)| [b, l]), notes)
}

/// Checks the body's extents (x, y, z as low and high) and the note naming the package.
fn check(
    reference: &str,
    pads: &[Pad],
    package: &str,
    x: (f64, f64),
    y: (f64, f64),
    z: (f64, f64),
) {
    let (found, notes) = read(reference, pads);
    let [(lo, hi), _] = found.unwrap_or_else(|| panic!("{package}: no body: {notes:?}"));
    for (k, want) in [x, y, z].into_iter().enumerate() {
        assert!(
            (lo[k] - want.0).abs() < 0.001 && (hi[k] - want.1).abs() < 0.001,
            "{package} axis {k}: {lo:?} {hi:?}"
        );
    }
    let note = format!(
        "1 component(s) have no usable 3D model; each got a standard {package} body \
         (recognized from its pads): {reference}"
    );
    assert!(notes.contains(&note), "{note}: {notes:?}");
}

fn usb() -> Vec<Pad> {
    let mut pads: Vec<Pad> = [(-1.25, -1.0), (1.25, -1.0), (1.25, 1.0), (-1.25, 1.0)]
        .iter()
        .map(|&(x, y)| Pad(x, y, 1.7, 1.7, 0.92))
        .collect();
    pads.push(Pad(-6.02, 3.71, 3.5, 3.5, 2.33));
    pads.push(Pad(6.02, 3.71, 3.5, 3.5, 2.33));
    pads
}

fn row(n: u8, pitch: f64, w: f64, h: f64, drill: f64) -> Vec<Pad> {
    (0..n)
        .map(|i| Pad(f64::from(i) * pitch, 0.0, w, h, drill))
        .collect()
}

fn tact() -> Vec<Pad> {
    vec![
        Pad(0.0, 0.0, 1.75, 1.75, 0.99),
        Pad(4.5, 0.0, 1.75, 1.75, 0.99),
        Pad(-1.25, 2.5, 2.1, 2.1, 1.3),
        Pad(5.75, 2.5, 2.1, 2.1, 1.3),
    ]
}

fn inductor(apart: f64, len: f64, cross: f64) -> Vec<Pad> {
    vec![
        Pad(-apart / 2.0, 0.0, len, cross, 0.0),
        Pad(apart / 2.0, 0.0, len, cross, 0.0),
    ]
}

#[test]
fn a_usb_b_receptacle() {
    check(
        "J1",
        &usb(),
        "USB-B receptacle",
        (-6.0, 6.0),
        (-2.5, 13.5),
        (0.0, 10.9),
    );
}

#[test]
fn screw_terminals_of_both_pitch_classes() {
    check(
        "J1",
        &row(2, 5.0, 2.6, 2.6, 1.3),
        "1x2 screw terminal, 5 mm",
        (-2.5, 7.5),
        (-4.05, 4.05),
        (0.0, 10.0),
    );
    check(
        "J2",
        &row(3, 5.08, 3.0, 3.0, 1.4),
        "1x3 screw terminal, 5.08 mm",
        (-2.54, 12.7),
        (-4.05, 4.05),
        (0.0, 10.0),
    );
    check(
        "J3",
        &row(3, 3.5, 2.4, 2.4, 1.2),
        "1x3 screw terminal, 3.5 mm",
        (-1.75, 8.75),
        (-3.5, 3.5),
        (0.0, 8.5),
    );
}

#[test]
fn a_right_angle_tactile_switch() {
    check(
        "SW1",
        &tact(),
        "right-angle 6 x 6 mm tactile switch",
        (-0.75, 5.25),
        (-0.5, 3.0),
        (0.0, 7.0),
    );
}

#[test]
fn locking_headers() {
    for (n, x) in [(2u8, (-1.27, 3.81)), (3, (-1.27, 6.35))] {
        let pads = row(n, 2.54, 1.74, 2.2, 1.2);
        check(
            "J1",
            &pads,
            &format!("1x{n} locking wire-to-board header, 2.54 mm"),
            x,
            (-2.9, 2.9),
            (0.0, 3.2),
        );
        let (found, _) = read("J1", &pads);
        let [_, (lo, hi)] = found.unwrap();
        assert!((lo[2] + 3.0).abs() < 0.001 && (hi[2] - 11.5).abs() < 0.001);
    }
}

#[test]
fn power_inductors_by_size() {
    check(
        "L1",
        &inductor(2.6, 1.4, 4.0),
        "4.0 x 4.0 mm power inductor",
        (-2.0, 2.0),
        (-2.0, 2.0),
        (0.1, 2.0),
    );
    check(
        "L2",
        &inductor(4.5, 2.0, 5.5),
        "6.5 x 6.5 mm power inductor",
        (-3.25, 3.25),
        (-3.25, 3.25),
        (0.1, 4.5),
    );
}

#[test]
fn patterns_that_are_not_sure_get_no_tall_body() {
    let tall = |reference: &str, pads: &[Pad]| {
        read(reference, pads).1.iter().any(|n| {
            [
                "USB-B",
                "screw terminal",
                "tactile",
                "locking",
                "power inductor",
            ]
            .iter()
            .any(|p| n.contains(p))
        })
    };
    // A radial capacitor's pads and drill, and a big one the designator says is a capacitor.
    assert!(!tall("J1", &row(2, 5.0, 2.0, 2.0, 1.0)));
    assert!(!tall("C1", &row(2, 5.0, 2.6, 2.6, 1.3)));
    // A plain pin header's drill, and another pitch.
    assert!(!tall("J1", &row(2, 2.54, 1.7, 1.7, 1.0)));
    assert!(!tall("J1", &row(2, 4.2, 2.6, 2.6, 1.3)));
    // Five pads are no USB-B, and a capacitor with an inductor's pads is no inductor.
    assert!(!tall("J1", &usb().into_iter().take(5).collect::<Vec<_>>()));
    assert!(!tall("C1", &inductor(4.5, 2.0, 5.5)));
    // A 4-pin part with other bracket spacing.
    let mut other = tact();
    other[3].0 = 6.5;
    assert!(!tall("SW1", &other));
}

/// Existing CC0 and openly licensed boards keep their bodies: no tall part is recognized on
/// them. The Altium boards are also held byte for byte by `altium_identity.rs`.
#[test]
fn existing_boards_get_no_tall_body() {
    for path in [
        "../kicad-pcb/tests/open-hardware/franzininho-diy/Franzininho-DIY.kicad_pcb",
        "../altium-pcbdoc/tests/boards/dense-board.PcbDoc",
    ] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
        let bytes = std::fs::read(&path).unwrap();
        let package = build(&path, &bytes, &[], &[], Copper::default()).unwrap();
        let found: Vec<&str> = package.manifest["notes"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|n| n["message"].as_str())
            .filter(|m| m.contains("got a standard"))
            .filter(|m| {
                [
                    "USB-B",
                    "screw terminal",
                    "tactile",
                    "locking",
                    "power inductor",
                ]
                .iter()
                .any(|p| m.contains(p))
            })
            .collect();
        assert!(found.is_empty(), "{}: {found:?}", path.display());
    }
}
