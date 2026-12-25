//! What [`gerber::read_set_for_design`] keeps beyond [`gerber::read_set`]: solder paste, assembly
//! and fabrication drawings, and part data fields. `design-set/README.txt` gives the numbers.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

use board_model::{
    Board, Contour, CopperItem, Graphic, LayerKind, LayerPurpose, PadPaste, ReadOutcome, Segment,
    Side,
};
use gerber::{read_set, read_set_for_design, SetFile};
use std::path::Path;

fn folder(name: &str) -> Vec<SetFile> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join(name);
    std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_none_or(|x| x != "txt"))
        .map(|p| SetFile {
            name: p.file_name().unwrap().to_str().unwrap().to_string(),
            bytes: std::fs::read(&p).unwrap(),
        })
        .collect()
}

fn design() -> ReadOutcome {
    read_set_for_design("design-F_Cu.gbr", &folder("design-set")).unwrap()
}

/// The area a closed contour covers, its arcs in steps of a degree or less.
fn area(contour: &Contour) -> f64 {
    let mut points = Vec::new();
    for s in &contour.segments {
        match s {
            Segment::Line { from, .. } => points.push((from.x, from.y)),
            Segment::Arc {
                center,
                radius,
                start_deg,
                ..
            } => {
                let sweep = s.sweep_deg().unwrap_or(360.0);
                for i in 0..720 {
                    let a = (start_deg + sweep * f64::from(i) / 720.0).to_radians();
                    points.push((center.x + radius * a.cos(), center.y + radius * a.sin()));
                }
            }
        }
    }
    let mut twice = 0.0;
    for (i, p) in points.iter().enumerate() {
        let q = points[(i + 1) % points.len()];
        twice += p.0 * q.1 - q.0 * p.1;
    }
    twice.abs() / 2.0
}

/// The area of each filled drawing on the layers `wanted` picks, smallest first.
fn areas(board: &Board, wanted: impl Fn(&board_model::Layer) -> bool) -> Vec<f64> {
    let mut out: Vec<f64> = board
        .graphics
        .iter()
        .filter_map(|g| match g {
            Graphic::Area { layer, contour, .. } if wanted(&board.layers[*layer]) => {
                Some(area(contour))
            }
            _ => None,
        })
        .collect();
    out.sort_by(f64::total_cmp);
    out
}

/// The two ends of a line, and its width.
type Drawn = ((f64, f64), (f64, f64), f64);

/// The two ends and the width of each line on the layers `wanted` picks, which hold nothing else.
fn lines(board: &Board, wanted: impl Fn(&board_model::Layer) -> bool) -> Vec<Drawn> {
    assert!(areas(board, &wanted).is_empty());
    let mut out = Vec::new();
    for g in &board.graphics {
        let Graphic::Path {
            layer,
            contour,
            width,
            ..
        } = g
        else {
            continue;
        };
        if !wanted(&board.layers[*layer]) {
            continue;
        }
        for s in &contour.segments {
            let Segment::Line { from, to } = s else {
                panic!("{s:?}");
            };
            out.push(((from.x, from.y), (to.x, to.y), *width));
        }
    }
    out
}

fn assert_areas(actual: &[f64], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len(), "{actual:?}");
    for (a, e) in actual.iter().zip(expected) {
        // Curves are flattened where areas are combined.
        assert!((a - e).abs() < 0.01, "{actual:?}");
    }
}

/// Each pad's part and number with what it says of its paste.
fn pasted(board: &Board) -> Vec<(String, Option<PadPaste>)> {
    let mut out: Vec<(String, Option<PadPaste>)> = board
        .copper
        .iter()
        .enumerate()
        .filter_map(|(i, c)| match c {
            CopperItem::PolygonPad { owner, number, .. } => Some((
                format!("{}.{}", owner.as_deref()?, number.as_deref()?),
                board.pad_paste.get(&i).copied(),
            )),
            _ => None,
        })
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

#[test]
fn paste_goes_to_the_pads_it_matches_and_is_drawn_elsewhere() {
    let out = design();
    let own = Some(PadPaste::Own(0.0));
    assert_eq!(
        pasted(&out.board),
        [
            ("R1.1".to_string(), own),
            ("R1.2".to_string(), own),
            ("U1.1".to_string(), Some(PadPaste::Off)),
            ("U1.2".to_string(), own),
        ]
    );
    assert_areas(
        &areas(&out.board, |l| {
            l.kind == LayerKind::Paste && l.side == Some(Side::Top)
        }),
        &[0.502655, 1.0, 1.196350],
    );
}

#[test]
fn assembly_and_fabrication_drawings_keep_their_purpose() {
    let board = design().board;
    let assembly = |l: &board_model::Layer| {
        l.kind == LayerKind::Other
            && l.side == Some(Side::Top)
            && l.purpose == Some(LayerPurpose::Assembly)
    };
    assert_eq!(lines(&board, assembly), [((4.0, 7.0), (8.0, 7.0), 0.1)]);
    let fabrication = |l: &board_model::Layer| {
        l.side.is_none()
            && l.purpose == Some(LayerPurpose::Other("fabrication drawing".to_string()))
    };
    assert_eq!(lines(&board, fabrication), [((1.0, 9.0), (3.0, 9.0), 0.1)]);
}

#[test]
fn component_attributes_become_part_fields() {
    let out = design();
    let r1 = out
        .board
        .components
        .iter()
        .find(|p| p.designator == "R1")
        .unwrap();
    let fields: Vec<(&str, &str)> = r1
        .properties
        .iter()
        .map(|(n, v)| (n.as_str(), v.as_str()))
        .collect();
    assert_eq!(
        fields,
        [
            ("Library description", "our library"),
            ("Library name", "passives"),
            ("Manufacturer", "Acme"),
            ("Manufacturer part number", "R-10K"),
            ("Mount type", "SMD"),
            ("Package description", "chip resistor"),
            ("Package name", "0603"),
            ("Supplier", "Shop: 123"),
            ("Supplier_2", "Other: 456"),
        ]
    );
    assert!(!out.notes.iter().any(|n| n.message.contains(".CMfr")));
}

#[test]
fn the_solid_of_a_board_is_read_without_them() {
    let files = folder("design-set");
    let plain = read_set("design-F_Cu.gbr", &files).unwrap();
    assert!(plain.board.pad_paste.is_empty());
    assert!(plain
        .board
        .layers
        .iter()
        .all(|l| !matches!(l.kind, LayerKind::Paste | LayerKind::Other)));
    assert!(plain
        .board
        .components
        .iter()
        .all(|p| p.properties.is_empty()));
    for wanted in ["omitted (paste", "omitted (assemblydrawing", ".CMfr on 1"] {
        assert!(
            plain.notes.iter().any(|n| n.message.contains(wanted)),
            "{wanted}: {:?}",
            plain.notes
        );
    }
    // What a design read adds comes after what was there, so no layer index changes.
    let design = design().board;
    assert_eq!(
        design.layers[..plain.board.layers.len()],
        plain.board.layers
    );
}

#[test]
fn the_paste_of_our_kicad_board_is_on_its_pads() {
    // kicad-all-features has 12 openings on top and 2 on the bottom, each a pad's own shape.
    let files = folder("boards/kicad-all-features");
    let board = read_set_for_design("k10-all-features-job.gbrjob", &files)
        .unwrap()
        .board;
    let own = board
        .pad_paste
        .values()
        .filter(|p| **p == PadPaste::Own(0.0))
        .count();
    assert_eq!(own, 14);
    assert!(areas(&board, |l| l.kind == LayerKind::Paste).is_empty());
    assert_eq!(
        board
            .layers
            .iter()
            .filter(|l| l.kind == LayerKind::Paste)
            .count(),
        2
    );
}

#[test]
fn many_flashes_and_a_detailed_macro_stay_bounded() {
    let mut paste = String::from("%TF.FileFunction,Paste,Top*%\n%FSLAX46Y46*%\n%MOMM*%\n%AMBIG*\n");
    for i in 0..2000 {
        paste.push_str(&format!("1,1,0.2,{},0*\n", f64::from(i) * 0.01));
    }
    paste.push_str("%\n%ADD10BIG*%\n%ADD11C,0.5*%\nD10*\nX0Y0D03*\nD11*\n");
    for i in 0..20_000_i64 {
        paste.push_str(&format!("X{}Y5000000D03*\n", i * 1_000_000));
    }
    paste.push_str("M02*\n");
    let mut files = folder("design-set");
    files.retain(|f| f.name != "design-F_Paste.gbr");
    files.push(SetFile {
        name: "design-F_Paste.gbr".into(),
        bytes: paste.into_bytes(),
    });
    // A component attribute past the longest value is skipped with the parser's note.
    for f in files
        .iter_mut()
        .filter(|f| f.name == "design-Components.gbr")
    {
        let long = format!("%TO.CMfr,{}*%", "x".repeat(2000));
        f.bytes = String::from_utf8_lossy(&f.bytes)
            .replace("%TO.CMfr,Acme*%", &long)
            .into_bytes();
    }
    let out = read_set_for_design("design-F_Cu.gbr", &files).unwrap();
    // The macro's 2000 areas are too detailed to merge, and the other flashes are one area each.
    let drawn = out
        .board
        .graphics
        .iter()
        .filter(|g| matches!(g, Graphic::Area { layer, .. } if out.board.layers[*layer].kind == LayerKind::Paste))
        .count();
    assert_eq!(drawn, 22_000);
    let r1 = out.board.components.iter().find(|p| p.designator == "R1");
    assert!(!r1.unwrap().properties.contains_key("Manufacturer"));
}
