#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
use board_model::{CopperItem, Graphic, InputFormat, LayerKind, Segment};
use ipc2581::Ipc2581;
use kicad_pcb::KiCad;

#[test]
fn paste_matches_paired_kicad_pads() {
    for (name, count) in [
        ("k10-one-resistor", 2),
        ("k10-one-bottom-resistor", 2),
        ("k10-model-placements", 8),
        ("k10-model-placements-library", 8),
    ] {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let xml = std::fs::read(root.join(format!("tests/boards/{name}.xml"))).unwrap();
        let source = if name.ends_with("-library") {
            root.join(format!("tests/boards/sources/{name}.kicad_pcb"))
        } else {
            root.join(format!("../kicad-pcb/tests/boards/{name}.kicad_pcb"))
        };
        let reference = KiCad.read(&std::fs::read(source).unwrap()).unwrap().board;
        let result = Ipc2581.read(&xml).unwrap();
        let paste: Vec<_> = result
            .board
            .graphics
            .iter()
            .filter_map(|g| match g {
                Graphic::Area {
                    layer,
                    contour,
                    holes,
                    owner,
                }
                    if result.board.layers[*layer].kind == LayerKind::Paste =>
                {
                    assert!(holes.is_empty());
                    Some((result.board.layers[*layer].side, contour, owner))
                }
                _ => None,
            })
            .collect();
        assert_eq!(paste.len(), count, "{name}");
        for (side, contour, owner) in paste {
            // These fixtures put paste on the same rectangles as their SMD copper pads.
            let matched = reference.copper.iter().any(|pad| {
                let CopperItem::Pad {
                    layer,
                    at,
                    shape,
                    size_x,
                    size_y,
                    rotation_deg,
                    owner: expected_owner,
                    ..
                } = pad
                else {
                    return false;
                };
                if reference.layers[*layer].side != side || owner != expected_owner {
                    return false;
                }
                assert_eq!(*shape, board_model::PadShape::Rectangle);
                let (sin, cos) = rotation_deg.to_radians().sin_cos();
                contour.segments.len() == 4
                    && contour.segments.iter().all(|s| {
                        let Segment::Line { from, .. } = s else {
                            return false;
                        };
                        let dx = from.x - at.x;
                        let dy = from.y - at.y;
                        let x = dx * cos + dy * sin;
                        let y = -dx * sin + dy * cos;
                        (x.abs() - size_x / 2.0).abs() < 0.001
                            && (y.abs() - size_y / 2.0).abs() < 0.001
                    })
            });
            assert!(matched, "{name}: {contour:?}");
        }
        assert!(!result
            .notes
            .iter()
            .any(|n| n.message.ends_with("paste features not read")));
    }
}

#[test]
fn unsupported_paste_shape_stays_reported() {
    let xml = include_str!("boards/k10-one-resistor.xml")
        .replace("<RectCenter width=", "<UnsupportedRect width=");
    let result = Ipc2581.read(xml.as_bytes()).unwrap();
    assert!(result
        .notes
        .iter()
        .any(|n| n.message.contains("unsupported paste shape")));
}

#[test]
fn unread_table_matches_every_export() {
    let names = [
        "empty-outline",
        "outline-shapes",
        "one-track-arc-via",
        "via-tenting-spans",
        "one-resistor",
        "one-bottom-resistor",
        "one-thru-hole-pads",
        "one-zone",
        "silkscreen",
        "four-layer-stackup",
        "model-placements",
        "model-placements-library",
    ];
    let table = include_str!("../../../docs/ipc2581/unread-kinds.md");
    let rows: Vec<Vec<&str>> = table
        .lines()
        .filter(|line| line.starts_with("| ") && !line.starts_with("| Kind"))
        .map(|line| line.split('|').map(str::trim).collect())
        .collect();
    for (column, name) in names.iter().enumerate() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("tests/boards/k10-{name}.xml"));
        let result = Ipc2581.read(&std::fs::read(path).unwrap()).unwrap();
        let mut actual = std::collections::BTreeMap::new();
        for note in &result.notes {
            if let Some(message) = note.message.strip_suffix(" not read") {
                let (count, kind) = message.split_once(' ').unwrap();
                actual.insert(kind, count.parse::<usize>().unwrap());
            }
        }
        for row in &rows {
            let kind = row[1];
            let baseline: usize = row[column + 2].parse().unwrap();
            let expected = if kind == "paste features" {
                0
            } else {
                baseline
            };
            assert_eq!(actual.remove(kind).unwrap_or(0), expected, "{name}: {kind}");
        }
        assert!(actual.is_empty(), "{name}: {actual:?}");
    }
}
