#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]
//! Layer mappings, and drawn features that cannot be placed.

use board_model::{
    Board, Contour, CopperItem, Graphic, InputFormat, LayerKind, LayerMap, ReadOutcome, Segment,
    Side,
};
use ipc2581::Ipc2581;

const DRAWINGS: &str = include_str!("twins/k10-drawings.C.mm.xml");
const TRACKS: &str = include_str!("boards/k10-one-track-arc-via.xml");
const VIAS: &str = include_str!("boards/k10-via-tenting-spans.xml");
const SILK: &str = include_str!("boards/k10-silkscreen.xml");

fn mapped(xml: &str, map: &str) -> ReadOutcome {
    Ipc2581
        .read_mapped(xml.as_bytes(), &LayerMap::parse(map).unwrap())
        .unwrap()
}

fn read(xml: &str) -> ReadOutcome {
    Ipc2581.read(xml.as_bytes()).unwrap()
}

fn refusal(xml: &str, map: &str) -> String {
    Ipc2581
        .read_mapped(xml.as_bytes(), &LayerMap::parse(map).unwrap())
        .unwrap_err()
        .to_string()
}

fn says(out: &ReadOutcome, text: &str) -> bool {
    out.notes.iter().any(|n| n.message.contains(text))
}

fn index(board: &Board, name: &str) -> usize {
    board.layers.iter().position(|l| l.name == name).unwrap()
}

fn layer_of(graphic: &Graphic) -> usize {
    let (Graphic::Line { layer, .. }
    | Graphic::Arc { layer, .. }
    | Graphic::Path { layer, .. }
    | Graphic::Area { layer, .. }) = graphic;
    *layer
}

fn on(board: &Board, name: &str) -> usize {
    let layer = index(board, name);
    board
        .graphics
        .iter()
        .filter(|g| layer_of(g) == layer)
        .count()
}

fn tenting(board: &Board) -> Vec<[Option<bool>; 2]> {
    board
        .copper
        .iter()
        .filter_map(|item| match item {
            CopperItem::Via { tented, .. } => Some(*tented),
            _ => None,
        })
        .collect()
}

#[test]
fn a_mapping_that_changes_no_role_changes_nothing() {
    let map = "F.Cu=copper-1\nB.Cu=copper-B.Cu\nF.Mask=mask-top\nB.Mask=mask-bottom\n\
               F.Silkscreen=silkscreen-top\nB.Silkscreen=silkscreen-bottom\n\
               F.Paste=paste-top\nB.Paste=paste-bottom";
    for xml in [
        DRAWINGS,
        TRACKS,
        SILK,
        VIAS,
        include_str!("boards/k10-one-zone.xml"),
        include_str!("cases/k10-fab-cases.xml"),
    ] {
        let (plain, out) = (read(xml), mapped(xml, map));
        assert_eq!(out.board, plain.board);
        assert!(says(&out, "F.Cu drawn as copper-1 (mapping)"));
        for note in &plain.notes {
            assert!(out.notes.contains(note), "{note:?}");
        }
    }
}

#[test]
fn two_copper_layers_change_places() {
    let plain = read(TRACKS).board;
    let out = mapped(TRACKS, "F.Cu=copper-B.Cu\nB.Cu=copper-F.Cu").board;
    let (front, back) = (index(&out, "F.Cu"), index(&out, "B.Cu"));
    assert_eq!(out.layers[front].side, Some(Side::Bottom));
    assert_eq!(out.layers[back].side, Some(Side::Top));
    assert_eq!(out.layers[front].position, plain.layers[back].position);
    assert_eq!(out.layers[back].position, plain.layers[front].position);
    let tracks = |board: &Board| -> Vec<CopperItem> {
        board
            .copper
            .iter()
            .filter(|c| matches!(c, CopperItem::Track { .. } | CopperItem::TrackArc { .. }))
            .cloned()
            .collect()
    };
    assert_eq!(tracks(&out).len(), 3);
    // Each keeps its layer, its shape, and its net; the layer is on the other side.
    assert_eq!(tracks(&out), tracks(&plain));
}

#[test]
fn a_copper_layer_that_is_left_out_loses_its_lines_only() {
    let out = mapped(TRACKS, "B.Cu=none");
    let front = index(&out.board, "F.Cu");
    let layers: Vec<usize> = out
        .board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Track { layer, .. } | CopperItem::TrackArc { layer, .. } => Some(*layer),
            _ => None,
        })
        .collect();
    assert_eq!(layers, [front, front]);
    assert_eq!(tenting(&out.board).len(), 1);
    assert!(says(&out, "B.Cu drawn as switched off (mapping)"));
    assert!(says(&out, "1 mapped artwork objects omitted by layer role"));
}

#[test]
fn a_layer_that_cannot_be_mapped_is_refused_by_name() {
    assert!(refusal(TRACKS, "Nope=silkscreen-top").contains("layer mapping: no layer named Nope"));
    assert!(refusal(TRACKS, "F.Cu=copper-9").contains("layer mapping: no copper layer 9"));
    assert!(refusal(TRACKS, "Edge.Cuts=silkscreen-top")
        .contains("layer mapping: Edge.Cuts is the board edge and keeps its role"));
    for name in ["DIELECTRIC_1", "F.Cu_B.Cu"] {
        let why = refusal(TRACKS, &format!("{name}=silkscreen-top"));
        assert!(
            why.contains(&format!("layer mapping: {name} holds no drawings")),
            "{why}"
        );
    }
    // The last entry for a layer wins, and a purpose that no layer has is only a note.
    let out = mapped(
        TRACKS,
        "F.Cu=none\nF.Cu=copper-1\npurpose:Body3D=silkscreen-top",
    );
    assert_eq!(out.board, read(TRACKS).board);
    assert!(says(&out, "no layer on this board matches purpose:Body3D"));
}

#[test]
fn a_mask_that_changes_its_role_takes_openings_and_tenting_along() {
    let plain = read(VIAS).board;
    let openings = |board: &Board, side: Side| {
        board
            .mask_openings
            .iter()
            .filter(|o| o.side == side)
            .count()
    };
    let (top, bottom) = (openings(&plain, Side::Top), openings(&plain, Side::Bottom));
    assert!(top > 0 && bottom > 0);

    let swapped = mapped(VIAS, "F.Mask=mask-bottom\nB.Mask=mask-top").board;
    assert_eq!(openings(&swapped, Side::Top), bottom);
    assert_eq!(openings(&swapped, Side::Bottom), top);
    let turned: Vec<_> = tenting(&plain).iter().map(|[a, b]| [*b, *a]).collect();
    assert_eq!(tenting(&swapped), turned);

    let out = mapped(VIAS, "F.Mask=silkscreen-top");
    assert_eq!(openings(&out.board, Side::Top), 0);
    assert_eq!(openings(&out.board, Side::Bottom), bottom);
    assert_eq!(on(&out.board, "F.Mask"), top);
    for (now, was) in tenting(&out.board).iter().zip(tenting(&plain)) {
        assert_eq!(*now, [None, was[1]]);
    }
    assert!(says(
        &out,
        "via tenting side(s) omitted: the layer mapping changes the solder mask"
    ));
}

fn segments(graphic: &Graphic) -> Vec<Segment> {
    match graphic {
        Graphic::Line { from, to, .. } => vec![Segment::Line {
            from: *from,
            to: *to,
        }],
        Graphic::Path { contour, .. } | Graphic::Area { contour, .. } => contour.segments.clone(),
        Graphic::Arc { .. } => Vec::new(),
    }
}

/// The box around the straight lines of a part's drawings on a layer.
fn part_box(board: &Board, layer: usize, part: &str) -> [f64; 4] {
    let mut out = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for graphic in &board.graphics {
        let (Graphic::Line { owner, .. }
        | Graphic::Arc { owner, .. }
        | Graphic::Path { owner, .. }
        | Graphic::Area { owner, .. }) = graphic;
        if layer_of(graphic) != layer || owner.as_deref() != Some(part) {
            continue;
        }
        for segment in segments(graphic) {
            if let Segment::Line { from, to } = segment {
                for p in [from, to] {
                    out = [
                        out[0].min(p.x),
                        out[1].min(p.y),
                        out[2].max(p.x),
                        out[3].max(p.y),
                    ];
                }
            }
        }
    }
    out
}

#[test]
fn a_courtyard_drawn_as_silkscreen_is_where_the_source_board_has_it() {
    let source = kicad_pcb::KiCad
        .read_mapped(
            include_bytes!("twins/k10-drawings.kicad_pcb"),
            &LayerMap::parse("F.CrtYd=silkscreen-top\nB.CrtYd=silkscreen-bottom").unwrap(),
        )
        .unwrap()
        .board;
    let named = mapped(
        DRAWINGS,
        "F.Courtyard=silkscreen-top\nB.Courtyard=silkscreen-bottom",
    );
    let purposes = mapped(
        DRAWINGS,
        "purpose:CourtyardTop=silkscreen-top\npurpose:CourtyardBottom=silkscreen-bottom",
    );
    assert_eq!(named.board, purposes.board);
    for (part, ours, theirs) in [
        ("R1", "F.Courtyard", "F.CrtYd"),
        ("R2", "F.Courtyard", "F.CrtYd"),
        ("R3", "B.Courtyard", "B.CrtYd"),
        ("R4", "B.Courtyard", "B.CrtYd"),
        ("R5", "B.Courtyard", "B.CrtYd"),
    ] {
        let ours = part_box(&named.board, index(&named.board, ours), part);
        let theirs = part_box(&source, index(&source, theirs), part);
        for (a, b) in ours.iter().zip(theirs) {
            assert!((a - b).abs() <= 0.001, "{part}: {ours:?} != {theirs:?}");
        }
    }
}

#[test]
fn a_filled_drawing_on_a_layer_mapped_to_a_mask_is_an_opening() {
    let plain = read(DRAWINGS).board;
    let out = mapped(DRAWINGS, "Build notes=mask-top").board;
    let new: Vec<&Contour> = out
        .mask_openings
        .iter()
        .filter(|o| !plain.mask_openings.contains(o))
        .map(|o| &o.contour)
        .collect();
    assert_eq!(new.len(), 1, "the filled triangle");
    assert!(new[0]
        .segments
        .iter()
        .any(|s| matches!(s, Segment::Line { from, .. }
            if (from.x - 136.0).abs() <= 0.001 && (from.y + 137.0).abs() <= 0.001)));
    // Its lines stay lines on that layer.
    assert!(on(&out, "Build notes") > 0);
    // Without a mapping nothing of the layer is read.
    assert_eq!(on(&plain, "Build notes"), 0);
}

#[test]
fn paste_and_silkscreen_follow_their_new_role() {
    let plain = read(DRAWINGS).board;
    let out = mapped(DRAWINGS, "F.Paste=silkscreen-top\nF.Silkscreen=none");
    let paste = index(&out.board, "F.Paste");
    assert_eq!(out.board.layers[paste].kind, LayerKind::Silkscreen);
    assert_eq!(on(&out.board, "F.Paste"), on(&plain, "F.Paste"));
    assert_eq!(on(&out.board, "F.Silkscreen"), 0);
    let lost = on(&plain, "F.Silkscreen");
    assert!(says(
        &out,
        &format!("{lost} mapped artwork objects omitted by layer role")
    ));
}

/// `new` in place of the first `old` after `from`.
fn change(xml: &str, from: &str, old: &str, new: &str) -> String {
    let at = xml.find(from).unwrap();
    let (head, tail) = xml.split_at(at);
    assert!(tail.contains(old), "{old}");
    format!("{head}{}", tail.replacen(old, new, 1))
}

const PLACE: &str = "<Location x=\"135.0\" y=\"-108.0\"/>";
const LOST: &str = "1 drawn features with a place or turn that cannot be read";

#[test]
fn a_drawing_without_a_readable_place_or_turn_is_left_out_alone() {
    let whole = read(SILK).board.graphics;
    let silk = "<LayerFeature layerRef=\"F.Silkscreen\">";
    for new in [
        "<Location x=\"oops\" y=\"-108.0\"/>".to_string(),
        "<Location x=\"135.0\" y=\"NaN\"/>".to_string(),
        "<Location y=\"-108.0\"/>".to_string(),
        "<Location x=\"1e9\" y=\"-108.0\"/>".to_string(),
        "<Location/>".to_string(),
        format!("{PLACE}<Xform rotation=\"oops\"/>"),
        format!("{PLACE}<Xform rotation=\"inf\"/>"),
        format!("<Xform rotation=\"\"/>{PLACE}"),
        // Both are damaged, and it is still one feature.
        "<Location x=\"\"/><Xform rotation=\"\"/>".to_string(),
    ] {
        let out = read(&change(SILK, silk, PLACE, &new));
        // The circle is gone, and everything before and after it stays.
        assert_eq!(out.board.graphics.len(), whole.len() - 1, "{new}");
        assert!(
            out.board.graphics.iter().all(|g| whole.contains(g)),
            "{new}"
        );
        assert!(says(&out, LOST), "{new}");
        assert!(!says(&out, "can open a net"), "{new}");
    }
    // A turn that can be read is no damage.
    let turned = format!("{PLACE}<Xform rotation=\"30.0\"/>");
    let out = read(&change(SILK, silk, PLACE, &turned));
    assert_eq!(out.board.graphics.len(), whole.len());
}

#[test]
fn copper_without_a_readable_place_says_that_a_net_can_be_open() {
    let plain = read(TRACKS).board;
    let front = "<LayerFeature layerRef=\"F.Cu\">";
    let out = read(&change(
        TRACKS,
        front,
        "<UserSpecial>",
        "<Location x=\"0.0\" y=\"oops\"/><UserSpecial>",
    ));
    // Its line and its arc are gone. The via and the back's line stay.
    assert_eq!(out.board.copper.len(), plain.copper.len() - 2);
    assert!(says(
        &out,
        "1 drawn features with a place or turn that cannot be read (copper is missing, which can \
         open a net) omitted"
    ));
    // A pad after the damaged feature in the same Set is still read.
    let out = read(&change(
        TRACKS,
        "<LayerFeature layerRef=\"B.Cu\">",
        "<UserSpecial>",
        "<Location x=\"0.0\" y=\"oops\"/><UserSpecial>",
    ));
    assert_eq!(out.board.copper.len(), plain.copper.len() - 1);
    assert_eq!(tenting(&out.board).len(), 1);
}

#[test]
fn a_bad_outline_or_layer_list_still_refuses_the_board() {
    let edge = change(
        include_str!("boards/k10-outline-shapes.xml"),
        "<LayerFeature layerRef=\"Edge.Cuts\">",
        "<Location x=\"110.0\"",
        "<Location x=\"oops\"",
    );
    assert!(Ipc2581.read(edge.as_bytes()).is_err());
    let layers = change(TRACKS, "<CadData>", " layerFunction=\"CONDUCTOR\"", "");
    assert!(Ipc2581.read(layers.as_bytes()).is_err());
}
