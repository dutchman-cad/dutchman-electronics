//! The mechanical-layer boards (tests/boards/README.txt, "objects on mechanical layers"). A plain
//! read shows the finished board: each object on a mechanical layer is left out with a note naming
//! the layer, and the rest of the board is unchanged. `read_with_mechanical` reads them too.

use altium_pcbdoc::Altium;
use board_model::{InputFormat, ReadOutcome, Severity, Side};

const TOLERANCE: f64 = 0.001;

fn read(name: &str) -> Result<ReadOutcome, Box<dyn std::error::Error>> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards")
        .join(name);
    Ok(Altium.read(&std::fs::read(path)?)?)
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= TOLERANCE
}

/// The messages of the Dropped notes, sorted.
fn dropped(out: &ReadOutcome) -> Vec<&str> {
    let mut d: Vec<&str> = out
        .notes
        .iter()
        .filter(|n| n.severity == Severity::Dropped)
        .map(|n| n.message.as_str())
        .collect();
    d.sort_unstable();
    d
}

#[test]
fn objects_on_mechanical_layers_are_left_out_with_a_note_each(
) -> Result<(), Box<dyn std::error::Error>> {
    // mechanical-layers: a track and two arcs on Mechanical 1, a fill and a text on
    // Mechanical 2, a triangular region on Mechanical 13; nothing else.
    let out = read("mechanical-layers.PcbDoc")?;
    assert!(out.board.copper.is_empty(), "{:?}", out.board.copper);
    assert!(out.board.graphics.is_empty(), "{:?}", out.board.graphics);
    assert!(out.board.texts.is_empty(), "{:?}", out.board.texts);
    assert!(out.board.components.is_empty());
    let d = dropped(&out);
    assert_eq!(d.len(), 5, "{d:?}");
    for (kind, count, layer) in [
        ("track", 1, "Mechanical 1"),
        ("arc", 2, "Mechanical 1"),
        ("fill", 1, "Mechanical 2"),
        ("text", 1, "Mechanical 2"),
        ("region", 1, "Mechanical 13"),
    ] {
        assert!(
            d.iter()
                .any(|m| m.starts_with(&format!("{count} {kind}(s)")) && m.contains(layer)),
            "no note for {count} {kind} on {layer}: {d:?}"
        );
    }
    Ok(())
}

#[test]
fn a_parts_outline_on_a_mechanical_pair_follows_it_to_the_bottom(
) -> Result<(), Box<dyn std::error::Error>> {
    // mechanical-pair-resistor: Mechanical 13 and 15 are a pair; R1 (one-resistor's) owns five
    // tracks on Mechanical 13. On mechanical-pair-bottom-resistor R1 was then flipped, and Altium
    // moved the five tracks to Mechanical 15.
    for (board, side, rotation, layer) in [
        (
            "mechanical-pair-resistor.PcbDoc",
            Side::Top,
            0.0,
            "Mechanical 13",
        ),
        (
            "mechanical-pair-bottom-resistor.PcbDoc",
            Side::Bottom,
            180.0,
            "Mechanical 15",
        ),
    ] {
        let out = read(board)?;
        let [r1] = out.board.components.as_slice() else {
            return Err(format!("{board}: {:?}", out.board.components).into());
        };
        assert_eq!(r1.designator, "R1");
        assert!(
            near(r1.at.x, 25.0) && near(r1.at.y, 15.0),
            "{board}: {:?}",
            r1.at
        );
        assert_eq!(r1.side, side, "{board}");
        assert!(
            near(r1.rotation_deg, rotation),
            "{board}: {}",
            r1.rotation_deg
        );
        // The two pads are read as on one-resistor; only the outline is left out.
        assert_eq!(out.board.copper.len(), 2, "{board}");
        let d = dropped(&out);
        assert_eq!(d.len(), 1, "{board}: {d:?}");
        assert!(
            d[0].starts_with("5 track(s)") && d[0].contains(layer),
            "{board}: {d:?}"
        );
    }
    Ok(())
}

#[test]
fn mapped_mechanical_artwork_keeps_its_geometry() -> Result<(), Box<dyn std::error::Error>> {
    use board_model::{Graphic, LayerKind, LayerMap};
    let bytes = include_bytes!("boards/mechanical-layers.PcbDoc");
    let mapping = LayerMap::parse(
        "Mechanical 1=silkscreen-top\nMechanical 2=silkscreen-bottom\nMechanical 13=copper-1",
    )?;
    let out = Altium.read_mapped(bytes, &mapping)?;
    assert!(out.board.copper.is_empty());
    assert_eq!(out.board.graphics.len(), 5);
    assert_eq!(out.board.texts.len(), 1);
    let line = out
        .board
        .graphics
        .iter()
        .find_map(|g| match g {
            Graphic::Line {
                from,
                to,
                width,
                layer,
                ..
            } => Some((from, to, width, layer)),
            _ => None,
        })
        .ok_or("missing mapped track")?;
    assert!(near(line.0.x, 5.0) && near(line.0.y, 5.0));
    assert!(near(line.1.x, 45.0) && near(line.1.y, 5.0));
    assert!(near(*line.2, 0.2));
    assert_eq!(
        out.board.layers.get(*line.3).map(|l| (l.kind, l.side)),
        Some((LayerKind::Silkscreen, Some(Side::Top)))
    );
    let text = out.board.texts.first().ok_or("missing mapped text")?;
    assert_eq!(text.content, "MECH");
    assert!(near(text.at.x, 20.0) && near(text.at.y, 10.0) && near(text.height, 1.5));
    assert!(dropped(&out).is_empty(), "{:?}", out.notes);
    assert!(out.notes.iter().any(|n| n
        .message
        .contains("no net, no plating, and no mask opening")));
    assert_eq!(
        out.notes
            .iter()
            .filter(|n| n.message.contains("drawn as"))
            .count(),
        3
    );
    Ok(())
}

#[test]
fn mapped_courtyard_keeps_its_rectangle() -> Result<(), Box<dyn std::error::Error>> {
    use board_model::{Graphic, LayerKind, LayerMap, LayerPurpose};

    // tests/boards/README.txt, mech-layer-kinds: R1's Top Courtyard is a rectangle
    // from (23.2, 14.0) to (26.8, 16.0), four tracks of width 0.050 mm.
    let bytes = include_bytes!("boards/mech-layer-kinds.PcbDoc");
    let mapping = LayerMap::parse("Top Courtyard=silkscreen-top")?;
    let out = Altium.read_mapped(bytes, &mapping)?;
    let (index, layer) = out
        .board
        .layers
        .iter()
        .enumerate()
        .find(|(_, layer)| layer.name == "Top Courtyard")
        .ok_or("missing courtyard layer")?;
    assert_eq!(layer.kind, LayerKind::Silkscreen);
    assert_eq!(layer.side, Some(Side::Top));
    assert_eq!(layer.purpose, Some(LayerPurpose::Courtyard));
    let lines: Vec<_> = out
        .board
        .graphics
        .iter()
        .filter_map(|graphic| match graphic {
            Graphic::Line {
                layer,
                from,
                to,
                width,
                owner,
            } if *layer == index => {
                assert!(near(*width, 0.050));
                assert_eq!(owner.as_deref(), Some("R1"));
                Some((from, to))
            }
            _ => None,
        })
        .collect();
    assert_eq!(lines.len(), 4);
    for ((ax, ay), (bx, by)) in [
        ((23.2, 14.0), (26.8, 14.0)),
        ((26.8, 14.0), (26.8, 16.0)),
        ((26.8, 16.0), (23.2, 16.0)),
        ((23.2, 16.0), (23.2, 14.0)),
    ] {
        assert!(
            lines.iter().any(|(a, b)| {
                (near(a.x, ax) && near(a.y, ay) && near(b.x, bx) && near(b.y, by))
                    || (near(b.x, ax) && near(b.y, ay) && near(a.x, bx) && near(a.y, by))
            }),
            "missing courtyard edge ({ax}, {ay}) to ({bx}, {by}): {lines:?}"
        );
    }
    assert!(!dropped(&out)
        .iter()
        .any(|note| note.contains("Top Courtyard")));
    Ok(())
}

#[test]
fn a_design_read_keeps_the_mechanical_layers() -> Result<(), Box<dyn std::error::Error>> {
    use board_model::{Graphic, LayerKind};
    // tests/boards/README.txt, mechanical-layers: the same objects as in the first test.
    let out = Altium.read_with_mechanical(include_bytes!("boards/mechanical-layers.PcbDoc"))?;
    assert!(out.board.copper.is_empty() && dropped(&out).is_empty());
    let layer = |i: usize| out.board.layers.get(i);
    let [text] = out.board.texts.as_slice() else {
        return Err(format!("{:?}", out.board.texts).into());
    };
    assert_eq!(text.content, "MECH");
    assert!(near(text.at.x, 20.0) && near(text.at.y, 10.0) && near(text.height, 1.5));
    assert_eq!(
        layer(text.layer).map(|l| l.name.as_str()),
        Some("Mechanical 2")
    );
    let mut found: Vec<(&str, &str)> = Vec::new();
    for graphic in &out.board.graphics {
        let (index, what) = match graphic {
            Graphic::Line { layer, .. } => (layer, "line"),
            Graphic::Arc { layer, .. } => (layer, "arc"),
            Graphic::Area { layer, .. } => (layer, "area"),
            Graphic::Path { layer, .. } => (layer, "path"),
        };
        let layer = layer(*index).ok_or("no layer")?;
        assert_eq!((layer.kind, layer.side), (LayerKind::Other, None));
        found.push((&layer.name, what));
    }
    found.sort_unstable();
    assert_eq!(
        found,
        [
            ("Mechanical 1", "arc"),
            ("Mechanical 1", "arc"),
            ("Mechanical 1", "line"),
            ("Mechanical 13", "area"),
            ("Mechanical 2", "area"),
        ]
    );
    // The layers a plain read gives are the same ones, and none is there twice.
    let plain = read("mechanical-layers.PcbDoc")?;
    let names = |o: &ReadOutcome| {
        let mut names: Vec<_> = o.board.layers.iter().map(|l| l.name.clone()).collect();
        names.sort_unstable();
        names
    };
    assert_eq!(names(&out), names(&plain));
    Ok(())
}

#[test]
fn a_design_read_knows_the_part_and_the_purpose_of_a_drawing(
) -> Result<(), Box<dyn std::error::Error>> {
    use board_model::{Graphic, LayerPurpose};
    // tests/boards/README.txt, mech-layer-kinds: four tracks of R1 on each of three layers, one
    // free track on Bottom Courtyard, and two texts of R1 on Top Designator.
    let out = Altium.read_with_mechanical(include_bytes!("boards/mech-layer-kinds.PcbDoc"))?;
    for (purpose, side, width, count, owner) in [
        (LayerPurpose::Courtyard, Side::Top, 0.05, 4, Some("R1")),
        (LayerPurpose::Assembly, Side::Top, 0.1, 4, Some("R1")),
        (
            LayerPurpose::ComponentOutline,
            Side::Top,
            0.1,
            4,
            Some("R1"),
        ),
        (LayerPurpose::Courtyard, Side::Bottom, 0.05, 1, None),
    ] {
        let lines = out.board.graphics.iter().filter(|g| {
            matches!(g, Graphic::Line { layer, width: w, owner: o, .. }
            if near(*w, width) && o.as_deref() == owner
                && out.board.layers.get(*layer).is_some_and(|l| {
                    l.purpose.as_ref() == Some(&purpose) && l.side == Some(side)
                }))
        });
        assert_eq!(lines.count(), count, "{purpose:?} {side:?}");
    }
    let mut heights = Vec::new();
    for text in &out.board.texts {
        let layer = out.board.layers.get(text.layer).ok_or("no layer")?;
        if layer.purpose == Some(LayerPurpose::Designator) {
            assert_eq!(text.component, Some(0));
            heights.push(text.height);
        }
    }
    heights.sort_by(f64::total_cmp);
    assert!(
        matches!(heights.as_slice(), [a, b] if near(*a, 0.5) && near(*b, 1.524)),
        "{heights:?}"
    );
    Ok(())
}
