//! `convert` with one layer mapped: only what is on that layer differs from the conversion without a
//! mapping, in every format. Zones and keepout areas go with their copper, and two copper layers can
//! become one.
#![cfg(all(
    feature = "altium",
    feature = "kicad",
    feature = "gerber",
    feature = "tscircuit",
    feature = "eagle",
    feature = "ipc2581",
    feature = "odbpp"
))]
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

use board_model::{
    Board, CopperItem, Graphic, Layer, LayerKind, LayerMap, Pour, ReadOutcome, Severity, Side,
};
use dutchman_electronics::package;
use std::collections::BTreeSet;
use std::path::Path;

/// Reads a board as `convert` does, with this text in place of another one in the file.
fn read_changed(
    board: &str,
    change: Option<(&str, &str)>,
    map: &str,
) -> Result<ReadOutcome, String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(board);
    let mut input = package::open(&path, &package::Open::default())?;
    if let Some((old, new)) = change {
        let text = String::from_utf8(input.bytes).unwrap();
        assert!(text.contains(old), "{board}: {old}");
        input.bytes = text.replacen(old, new, 1).into_bytes();
    }
    package::read_design_mapped(&input, None, None, &LayerMap::parse(map)?).map(|(_, out)| out)
}

fn read(board: &str, map: &str) -> Result<ReadOutcome, String> {
    read_changed(board, None, map)
}

fn layer_of(graphic: &mut Graphic) -> &mut usize {
    let (Graphic::Line { layer, .. }
    | Graphic::Arc { layer, .. }
    | Graphic::Path { layer, .. }
    | Graphic::Area { layer, .. }) = graphic;
    layer
}

fn named(board: &Board, name: &str) -> usize {
    let found = board.layers.iter().position(|l| l.name == name);
    found.unwrap_or_else(|| {
        let names: Vec<&str> = board.layers.iter().map(|l| l.name.as_str()).collect();
        panic!("no layer {name} among {names:?}")
    })
}

fn is_top_ink(layer: &Layer) -> bool {
    layer.kind == LayerKind::Silkscreen && layer.side == Some(Side::Top)
}

fn says(out: &ReadOutcome, words: &str) -> bool {
    let mut dropped = out.notes.iter().filter(|n| n.severity == Severity::Dropped);
    dropped.any(|n| n.message.contains(words))
}

/// A board with a drawing layer. `change` puts something on that layer when the board has nothing
/// there.
struct Row {
    format: &'static str,
    board: &'static str,
    change: Option<(&'static str, &'static str)>,
    drawing: &'static str,
}

const ROWS: [Row; 9] = [
    Row {
        format: "KiCad",
        board: "kicad-pcb/tests/boards/k10-feature-sweep.kicad_pcb",
        change: None,
        drawing: "F.Fab",
    },
    Row {
        format: "KiCad, layers of notes",
        board: "kicad-pcb/tests/boards/fab-layers.kicad_pcb",
        change: None,
        drawing: "Dwgs.User",
    },
    Row {
        format: "KiCad, with zones and a keepout area",
        board: "kicad-pcb/tests/boards/k10-zone-layers.kicad_pcb",
        change: Some((
            "\t(zone",
            "\t(gr_line (start 101 101) (end 105 101) (stroke (width 0.2) (type solid)) \
             (layer \"Dwgs.User\") (uuid \"00000000-0000-4000-8000-000000000001\"))\n\t(zone",
        )),
        drawing: "Dwgs.User",
    },
    Row {
        format: "Altium",
        board: "altium-pcbdoc/tests/boards/mechanical-pair-resistor.PcbDoc",
        change: None,
        drawing: "Mechanical 13",
    },
    Row {
        format: "tscircuit",
        board: "tscircuit-json/tests/boards/feature-sweep/feature-sweep.circuit.json",
        change: None,
        drawing: "courtyard-top",
    },
    Row {
        format: "Eagle, with a zone",
        board: "eagle-brd/tests/boards/fusion/f08-4layer/f08-4layer.brd",
        change: Some((
            "<plain>",
            "<plain><wire x1=\"5\" y1=\"20\" x2=\"8\" y2=\"20\" width=\"0.2\" layer=\"51\"/>",
        )),
        drawing: "tDocu",
    },
    Row {
        format: "IPC-2581",
        board: "ipc2581/tests/twins/k10-drawings.C.mm.xml",
        change: None,
        drawing: "F.Fab",
    },
    Row {
        format: "ODB++",
        board: "odbpp/tests/cases/fab-layers",
        change: None,
        drawing: "USER.DRAWINGS",
    },
    Row {
        format: "ODB++, another layer",
        board: "odbpp/tests/cases/fab-layers",
        change: None,
        drawing: "MARGIN",
    },
];

#[test]
fn a_mapped_drawing_layer_changes_nothing_else() {
    for row in &ROWS {
        let plain = read_changed(row.board, row.change, "").unwrap().board;
        let from = named(&plain, row.drawing);
        let ink = plain.layers.iter().position(is_top_ink);
        let ink = ink.unwrap_or_else(|| panic!("{}: no top silkscreen", row.format));

        // The same board, with the objects of that layer on the top silkscreen.
        let mut expected = plain.clone();
        let mut moved = 0;
        for graphic in &mut expected.graphics {
            let layer = layer_of(graphic);
            if *layer == from {
                *layer = ink;
                moved += 1;
            }
        }
        for text in &mut expected.texts {
            if text.layer == from {
                text.layer = ink;
                moved += 1;
            }
        }
        for dimension in &mut expected.dimensions {
            if dimension.layer == from {
                dimension.layer = ink;
            }
        }
        assert!(moved > 0, "{}: nothing on {}", row.format, row.drawing);
        let map = format!("{}=silkscreen-top", row.drawing);
        let out = read_changed(row.board, row.change, &map).unwrap();
        assert_eq!(out.board, expected, "{}", row.format);
    }
}

#[test]
fn a_drawing_layer_left_out_takes_only_its_own_objects() {
    for row in &ROWS {
        let plain = read_changed(row.board, row.change, "").unwrap().board;
        let from = named(&plain, row.drawing);
        let map = format!("{}=none", row.drawing);
        let mut out = read_changed(row.board, row.change, &map).unwrap().board;
        let mut rest = plain.clone();
        rest.graphics.retain_mut(|g| *layer_of(g) != from);
        rest.texts.retain(|t| t.layer != from);
        // These hold places in the lists above, which are shorter now.
        for board in [&mut rest, &mut out] {
            board.dimensions.clear();
            board.marks = Default::default();
            board.appearance.line_styles.clear();
        }
        assert_eq!(out, rest, "{}", row.format);
    }
}

/// The drawing files of a Gerber set that have no role are read only for a mapping.
#[test]
fn a_gerber_file_without_a_role_joins_the_file_that_has_it() {
    let board = "gerber/tests/boards/kicad-all-features-plain/k10-all-features-F_Cu.gtl";
    let plain = read(board, "").unwrap().board;
    let drawing = "k10-all-features-F_Fab.gbr";
    assert!(!plain.layers.iter().any(|l| l.name == drawing));
    let ink = plain.layers.iter().position(is_top_ink).unwrap();
    let out = read(board, &format!("{drawing}=silkscreen-top"))
        .unwrap()
        .board;

    // Its own layer comes after all others, and is empty.
    assert_eq!(out.layers[..plain.layers.len()], plain.layers);
    assert_eq!(out.layers.len(), plain.layers.len() + 1);
    let mut rest = plain.graphics.iter().peekable();
    let mut more = 0;
    for graphic in &out.graphics {
        if rest.peek() == Some(&graphic) {
            rest.next();
        } else {
            assert_eq!(*layer_of(&mut graphic.clone()), ink);
            more += 1;
        }
    }
    assert!(rest.next().is_none(), "a drawing of the set is missing");
    assert!(more > 0);
    let expected = Board {
        layers: out.layers.clone(),
        graphics: out.graphics.clone(),
        ..plain
    };
    assert_eq!(out, expected);
}

/// The legend of a Gerber set goes to the other face and joins the legend there.
#[test]
fn two_gerber_files_can_have_one_role() {
    let board = "gerber/tests/boards/kicad-all-features/k10-all-features-job.gbrjob";
    let plain = read(board, "").unwrap().board;
    let (front, back) = (
        "k10-all-features-F_Silkscreen.gto",
        "k10-all-features-B_Silkscreen.gbo",
    );
    let (from, to) = (named(&plain, front), named(&plain, back));
    let mut expected = plain.clone();
    for graphic in &mut expected.graphics {
        let layer = layer_of(graphic);
        if *layer == from {
            *layer = to;
        }
    }
    let out = read(board, &format!("{front}=silkscreen-bottom")).unwrap();
    assert_eq!(out.board, expected);
}

/// The names of the layers a zone is on.
fn on<'a>(board: &'a Board, pour: &Pour) -> BTreeSet<&'a str> {
    let name = |layer: &usize| board.layers[*layer].name.as_str();
    pour.layers.iter().map(name).collect()
}

#[test]
fn zones_go_with_copper_that_moves() {
    for (board, front, back, last) in [
        (
            "kicad-pcb/tests/boards/k10-zone-layers.kicad_pcb",
            "F.Cu",
            "B.Cu",
            2,
        ),
        (
            "altium-pcbdoc/tests/boards/pour-modes.PcbDoc",
            "Top Layer",
            "Bottom Layer",
            2,
        ),
        (
            "eagle-brd/tests/boards/fusion/f08-4layer/f08-4layer.brd",
            "Top",
            "Bottom",
            4,
        ),
    ] {
        let plain = read(board, "").unwrap().board;
        assert!(!plain.pours.is_empty(), "{board}");
        let map = format!("{front}=copper-{last}\n{back}=copper-1");
        let out = read(board, &map).unwrap().board;
        assert_eq!(out.pours.len(), plain.pours.len(), "{board}");
        for (before, after) in plain.pours.iter().zip(&out.pours) {
            let swapped: BTreeSet<&str> = on(&plain, before)
                .into_iter()
                .map(|name| match name {
                    name if name == front => back,
                    name if name == back => front,
                    name => name,
                })
                .collect();
            assert_eq!(on(&out, after), swapped, "{board}");
            assert_eq!(after.outline, before.outline, "{board}");
            assert_eq!(after.net, before.net, "{board}");
            assert_eq!(after.fill, before.fill, "{board}");
            assert_eq!(after.thermal, before.thermal, "{board}");
            assert_eq!(after.copper.len(), before.copper.len(), "{board}");
        }
        assert_eq!(
            out.zone_settings.pours, plain.zone_settings.pours,
            "{board}"
        );
        assert_eq!(out.layers, plain.layers, "{board}");
        assert_eq!(out.strata, plain.strata, "{board}");
        assert_eq!(out.nets_stated, plain.nets_stated, "{board}");
        assert_eq!(out.keepouts.len(), plain.keepouts.len(), "{board}");
    }
}

/// `both` is on two layers, `over` on the front, and `under` on the back
/// (`k10-zone-layers.README.txt`).
#[test]
fn a_zone_loses_the_layers_that_are_copper_no_more() {
    let board = "kicad-pcb/tests/boards/k10-zone-layers.kicad_pcb";
    let plain = read(board, "").unwrap().board;
    assert_eq!(plain.pours.len(), 3);
    for role in ["none", "silkscreen-bottom"] {
        let out = read(board, &format!("B.Cu={role}")).unwrap();
        assert_eq!(out.board.pours.len(), 2, "{role}");
        for pour in &out.board.pours {
            assert_eq!(on(&out.board, pour), BTreeSet::from(["F.Cu"]), "{role}");
        }
        assert!(
            says(
                &out,
                "of net A on B.Cu was omitted: no layer of it is copper after the layer mapping"
            ),
            "{role}: {:?}",
            out.notes
        );
        assert!(
            says(
                &out,
                "of net GND was omitted on B.Cu, which the layer mapping takes from the copper; it \
                 stays on F.Cu"
            ),
            "{role}: {:?}",
            out.notes
        );
        assert_eq!(out.board.keepouts.len(), 1, "{role}");
        assert_eq!(out.board.keepouts[0].layers, [named(&out.board, "F.Cu")]);
    }
}

/// How many tracks, arcs, and areas of copper a layer has.
fn copper_on(board: &Board, layer: usize) -> usize {
    let on = |item: &&CopperItem| {
        matches!(
            item,
            CopperItem::Track { layer: at, .. }
            | CopperItem::TrackArc { layer: at, .. }
            | CopperItem::Region { layer: at, .. } if *at == layer
        )
    };
    board.copper.iter().filter(on).count()
}

const TRACKS: &str = "kicad-pcb/tests/boards/k10-one-track-arc-via.kicad_pcb";

/// Gerber files are in `crates/gerber/tests/design_mapping.rs`.
#[test]
fn two_copper_layers_in_one_place_are_one_layer() {
    let inner = "[{\"type\":\"pcb_trace\",\"pcb_trace_id\":\"joined\",\"route\":[\
        {\"route_type\":\"wire\",\"x\":-5,\"y\":10,\"width\":0.2,\"layer\":\"inner1\"},\
        {\"route_type\":\"wire\",\"x\":5,\"y\":10,\"width\":0.2,\"layer\":\"inner1\"}]},";
    for (board, change, from, to, role) in [
        (TRACKS, None, "B.Cu", "F.Cu", "copper-1"),
        (
            "altium-pcbdoc/tests/boards/four-layer.PcbDoc",
            None,
            "Layer 2",
            "Layer 1",
            "copper-2",
        ),
        (
            "tscircuit-json/tests/boards/four-layer.circuit.json",
            Some(("[", inner)),
            "inner1",
            "top",
            "copper-1",
        ),
        (
            "eagle-brd/tests/boards/fusion/f08-4layer/f08-4layer.brd",
            None,
            "Bottom",
            "Top",
            "copper-1",
        ),
        (
            "ipc2581/tests/boards/k10-one-track-arc-via.xml",
            None,
            "B.Cu",
            "F.Cu",
            "copper-1",
        ),
        (
            "odbpp/tests/boards/k10-one-track-arc-via",
            None,
            "B.CU",
            "F.CU",
            "copper-1",
        ),
    ] {
        let plain = read_changed(board, change, "").unwrap().board;
        let (source, target) = (named(&plain, from), named(&plain, to));
        let (one, other) = (copper_on(&plain, source), copper_on(&plain, target));
        assert!(one > 0 && other > 0, "{board}: {one} and {other}");
        let out = read_changed(board, change, &format!("{from}={role}")).unwrap();
        assert_eq!(copper_on(&out.board, source), 0, "{board}");
        assert_eq!(copper_on(&out.board, target), one + other, "{board}");
        assert_eq!(out.board.layers, plain.layers, "{board}");
        assert_eq!(out.board.graphics, plain.graphics, "{board}");
    }
}

/// The track of GND on the back lies under the track of SIG on the front here.
#[test]
fn copper_layers_that_short_two_nets_are_named() {
    let crossing = Some(("(start 110 120)", "(start 115 105)"));
    read_changed(TRACKS, crossing, "").unwrap();
    let shorts = |out: &ReadOutcome| {
        let words = "layer mapping: F.Cu and B.Cu are one copper layer now, and copper of the \
                     nets GND and SIG touches there";
        out.notes
            .iter()
            .any(|n| n.severity == Severity::Warning && n.message.starts_with(words))
    };
    let joined = read_changed(TRACKS, crossing, "B.Cu=copper-1").unwrap();
    assert!(shorts(&joined), "{:?}", joined.notes);
    // A swap shorts nothing.
    let swapped = read_changed(TRACKS, crossing, "B.Cu=copper-1\nF.Cu=copper-2").unwrap();
    assert!(!shorts(&swapped), "{:?}", swapped.notes);
}

/// The layer of the outline is accepted where a read accepts it, and the board keeps its edge.
#[test]
fn a_mapping_of_the_outline_layer_stays_accepted() {
    for (board, edge) in [
        (TRACKS, "Edge.Cuts"),
        (
            "eagle-brd/tests/boards/fusion/f03-smd/f03-smd.brd",
            "Dimension",
        ),
    ] {
        let plain = read(board, "").unwrap().board;
        for role in ["silkscreen-top", "none"] {
            let out = read(board, &format!("{edge}={role}")).unwrap();
            assert_eq!(out.board, plain, "{board}: {role}");
            let kept = format!(
                "layer mapping: {edge} is the board edge and keeps its role in the new file"
            );
            assert!(out.notes.iter().any(|n| n.message == kept), "{board}");
        }
    }
}
