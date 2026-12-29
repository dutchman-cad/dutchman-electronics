//! One table of layer mappings, on a board of ours for each format that takes one: the same mapping
//! means the same in every format, and `layers` and `convert` agree.
#![cfg(all(
    feature = "altium",
    feature = "kicad",
    feature = "gerber",
    feature = "tscircuit",
    feature = "eagle",
    feature = "ipc2581",
    feature = "odbpp"
))]
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use board_model::{Board, CopperItem, DrawnAs, Graphic, Layer, LayerKind, LayerMap, Side};
use dutchman_electronics::package;
use std::path::{Path, PathBuf};

/// A format's board, and what its file calls the layers of the table.
struct Row {
    format: &'static str,
    board: &'static str,
    front: &'static str,
    back: &'static str,
    /// The role of the back copper.
    last: &'static str,
    front_silk: &'static str,
    back_silk: &'static str,
    /// A board with something on the front solder mask, and that layer.
    masked: &'static str,
    front_mask: &'static str,
    /// The words for a name that no layer has. The Gerber reader has its own.
    unknown: &'static str,
    /// The layer of the outline where an entry for it is refused, and whether `layers` refuses it
    /// too. The other formats take the entry, or have no layer for the outline.
    edge: Option<(&'static str, bool)>,
    /// Entries for every case.
    always: &'static str,
    /// A Gerber set gives one role to one file, so the file that has a role leaves it first. Its
    /// copper is read by another way than its other artwork, so shapes are not counted alike.
    one_file_per_role: bool,
}

const GERBER: &str = "gerber/tests/boards/kicad-all-features/k10-all-features-job.gbrjob";

const ROWS: [Row; 7] = [
    Row {
        format: "KiCad",
        board: "kicad-pcb/tests/boards/k10-one-resistor.kicad_pcb",
        front: "F.Cu",
        back: "B.Cu",
        last: "copper-2",
        front_silk: "F.SilkS",
        back_silk: "B.SilkS",
        masked: "kicad-pcb/tests/boards/k10-mask-shapes.kicad_pcb",
        front_mask: "F.Mask",
        unknown: "layer mapping: no layer named No Such Layer",
        edge: None,
        always: "",
        one_file_per_role: false,
    },
    Row {
        format: "Altium",
        board: "altium-pcbdoc/tests/boards/one-resistor.PcbDoc",
        front: "Top Layer",
        back: "Bottom Layer",
        last: "copper-2",
        front_silk: "Top Overlay",
        back_silk: "Bottom Overlay",
        masked: "altium-pcbdoc/tests/boards/solder-mask-region.PcbDoc",
        front_mask: "Top Solder",
        unknown: "layer mapping: no layer named No Such Layer",
        edge: None,
        always: "",
        one_file_per_role: false,
    },
    Row {
        format: "Gerber",
        board: GERBER,
        front: "k10-all-features-F_Cu.gtl",
        back: "k10-all-features-B_Cu.gbl",
        last: "copper-4",
        front_silk: "k10-all-features-F_Silkscreen.gto",
        back_silk: "k10-all-features-B_Silkscreen.gbo",
        masked: GERBER,
        front_mask: "k10-all-features-F_Mask.gts",
        unknown: "unknown layer No Such Layer",
        edge: None,
        // Without the drill files, the lands of the holes are copper of each layer.
        always: "k10-all-features-PTH.drl=none\nk10-all-features-NPTH.drl=none\n\
                 k10-all-features-front-in1.drl=none\nk10-all-features-in1-in2.drl=none\n",
        one_file_per_role: true,
    },
    Row {
        format: "tscircuit",
        board: "tscircuit-json/tests/boards/feature-sweep/feature-sweep.circuit.json",
        front: "top",
        back: "bottom",
        last: "copper-bottom",
        front_silk: "silkscreen-top",
        back_silk: "silkscreen-bottom",
        masked: "tscircuit-json/tests/boards/feature-sweep/feature-sweep.circuit.json",
        front_mask: "mask-top",
        unknown: "layer mapping: no layer named No Such Layer",
        edge: Some(("outline", false)),
        always: "",
        one_file_per_role: false,
    },
    Row {
        format: "Eagle",
        board: "eagle-brd/tests/boards/fusion/f03-smd/f03-smd.brd",
        front: "Top",
        back: "Bottom",
        last: "copper-Bottom",
        front_silk: "tPlace",
        back_silk: "bPlace",
        masked: "eagle-brd/tests/boards/fusion/f03-smd/f03-smd.brd",
        front_mask: "tStop",
        unknown: "layer mapping: no layer named No Such Layer",
        edge: None,
        always: "",
        one_file_per_role: false,
    },
    Row {
        format: "IPC-2581",
        board: "ipc2581/tests/boards/k10-one-resistor.xml",
        front: "F.Cu",
        back: "B.Cu",
        last: "copper-2",
        front_silk: "F.Silkscreen",
        back_silk: "B.Silkscreen",
        masked: "ipc2581/tests/boards/k10-one-resistor.xml",
        front_mask: "F.Mask",
        unknown: "layer mapping: no layer named No Such Layer",
        edge: Some(("Edge.Cuts", true)),
        always: "",
        one_file_per_role: false,
    },
    Row {
        format: "ODB++",
        board: "odbpp/tests/boards/k10-one-resistor",
        front: "F.CU",
        back: "B.CU",
        last: "copper-2",
        front_silk: "F.SILKSCREEN",
        back_silk: "B.SILKSCREEN",
        masked: "odbpp/tests/boards/k10-one-resistor",
        front_mask: "F.MASK",
        unknown: "layer mapping: no layer named No Such Layer",
        edge: Some(("EDGE.CUTS", true)),
        always: "",
        one_file_per_role: false,
    },
];

fn path(board: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(board)
}

/// Reads a board as `convert` does. A purpose that no layer drawn here has stands for no mapping, so
/// that every read of the table goes the same way.
fn read(row: &Row, board: &str, entries: &str) -> Result<Board, String> {
    let map = LayerMap::parse(&format!("purpose:Body3D=none\n{}{entries}", row.always))?;
    let mut input = package::open(&path(board), &package::Open::default())?;
    match row.format {
        "Eagle" => {
            // The stop masks of its pads are settings of the pads. This is a drawn opening.
            let text = String::from_utf8(input.bytes).unwrap();
            assert!(text.contains("<plain>"));
            let drawn = "<plain><rectangle x1=\"5\" y1=\"20\" x2=\"8\" y2=\"22\" layer=\"29\"/>";
            input.bytes = text.replacen("<plain>", drawn, 1).into_bytes();
        }
        "tscircuit" => {
            // The mask of this board covers its front pour. Without it, the pour is an opening.
            let mut elements: serde_json::Value = serde_json::from_slice(&input.bytes).unwrap();
            let pour = elements.as_array_mut().unwrap().iter_mut();
            let mut pour = pour.filter(|e| e["type"] == "pcb_copper_pour" && e["layer"] == "top");
            pour.next().unwrap()["covered_with_solder_mask"] = false.into();
            input.bytes = serde_json::to_vec(&elements).unwrap();
        }
        _ => {}
    }
    package::read_design_mapped(&input, None, None, &map).map(|(_, out)| out.board)
}

fn drawn_as(row: &Row, entries: &str, name: &str) -> Result<DrawnAs, String> {
    let map = LayerMap::parse(&format!("{}{entries}", row.always))?;
    let (_, listed) = package::list_layers_mapped(&path(row.board), None, &map)?;
    let found = listed.iter().find(|l| l.name == name);
    Ok(found.unwrap().drawn_as)
}

fn is(layer: &Layer, kind: LayerKind, side: Side) -> bool {
    let copper = |k| matches!(k, LayerKind::Copper | LayerKind::Plane);
    (layer.kind == kind || copper(layer.kind) && copper(kind)) && layer.side == Some(side)
}

fn layer_of(graphic: &Graphic) -> usize {
    let (Graphic::Line { layer, .. }
    | Graphic::Arc { layer, .. }
    | Graphic::Path { layer, .. }
    | Graphic::Area { layer, .. }) = graphic;
    *layer
}

/// How many objects a face has in a role, whatever layer of the board they are on. A pad on all
/// copper counts on both faces. A drill without copper and a via count on none.
fn count(board: &Board, kind: LayerKind, side: Side) -> usize {
    let on = |index: usize| board.layers.get(index).is_some_and(|l| is(l, kind, side));
    let everywhere = |index: usize| {
        kind == LayerKind::Copper
            && board.layers.get(index).is_some_and(|l| {
                l.kind == LayerKind::Copper && l.side.is_none() && l.position.is_none()
            })
    };
    let copper = board.copper.iter().filter(|item| match item {
        CopperItem::Track { layer, .. }
        | CopperItem::TrackArc { layer, .. }
        | CopperItem::Region { layer, .. } => on(*layer),
        CopperItem::Pad { layer, .. } => on(*layer) || everywhere(*layer),
        CopperItem::PolygonPad { layer, shapes, .. } => {
            !shapes.is_empty() && (on(*layer) || everywhere(*layer))
        }
        CopperItem::Via { .. } => false,
    });
    let graphics = board.graphics.iter().filter(|g| on(layer_of(g)));
    let texts = board.texts.iter().filter(|t| on(t.layer));
    let openings = board
        .mask_openings
        .iter()
        .filter(|o| kind == LayerKind::SolderMask && o.side == side);
    copper.count() + graphics.count() + texts.count() + openings.count()
}

/// The counts of copper, silkscreen, and solder mask, each on the front and the back.
fn counts(board: &Board) -> [[usize; 2]; 3] {
    [
        LayerKind::Copper,
        LayerKind::Silkscreen,
        LayerKind::SolderMask,
    ]
    .map(|kind| [Side::Top, Side::Bottom].map(|side| count(board, kind, side)))
}

const FRONT: usize = 0;
const BACK: usize = 1;

#[test]
fn a_layer_mapped_to_its_own_role_changes_nothing() {
    for row in &ROWS {
        let plain = read(row, row.board, "").unwrap();
        let [[front, _], [silk, _], _] = counts(&plain);
        assert!(front > 0 && silk > 0, "{}", row.format);
        let entries = format!(
            "{}=copper-1\n{}={}\n{}=silkscreen-top",
            row.front, row.back, row.last, row.front_silk
        );
        let same = read(row, row.board, &entries).unwrap();
        assert_eq!(counts(&same), counts(&plain), "{}", row.format);
        assert_eq!(same.copper, plain.copper, "{}", row.format);
        // The last entry for a layer holds.
        let twice = format!("{}=none\n{entries}", row.front);
        let twice = read(row, row.board, &twice).unwrap();
        assert_eq!(counts(&twice), counts(&plain), "{}", row.format);
        assert_eq!(
            drawn_as(row, &entries, row.front).unwrap(),
            DrawnAs::Copper(Some(1)),
            "{}",
            row.format
        );
    }
}

#[test]
fn two_copper_layers_change_places() {
    for row in &ROWS {
        let [before, silk, mask] = counts(&read(row, row.board, "").unwrap());
        let entries = format!("{}={}\n{}=copper-1", row.front, row.last, row.back);
        let [after, silk_after, mask_after] = counts(&read(row, row.board, &entries).unwrap());
        assert_eq!(silk_after, silk, "{}", row.format);
        assert_eq!(mask_after, mask, "{}", row.format);
        if row.one_file_per_role {
            assert!(after[FRONT] > 0 && after[BACK] > 0, "{}", row.format);
        } else {
            assert_eq!(
                after,
                [before[BACK], before[FRONT]],
                "{}: {before:?}",
                row.format
            );
        }
        let listed = |entries: &str, name: &str| drawn_as(row, entries, name).unwrap();
        assert_eq!(
            [listed(&entries, row.front), listed(&entries, row.back)],
            [listed("", row.back), listed("", row.front)],
            "{}",
            row.format
        );
    }
}

#[test]
fn copper_becomes_artwork_and_artwork_copper() {
    for row in &ROWS {
        let [_, silk, mask] = counts(&read(row, row.board, "").unwrap());
        let leaves = |name: &str| match row.one_file_per_role {
            true => format!("{name}=none\n"),
            false => String::new(),
        };
        let entries = format!("{}{}=silkscreen-bottom", leaves(row.back_silk), row.front);
        let [copper, ink, openings] = counts(&read(row, row.board, &entries).unwrap());
        assert_eq!(copper[FRONT], 0, "{}", row.format);
        assert_eq!(ink[FRONT], silk[FRONT], "{}", row.format);
        let already = if row.one_file_per_role { 0 } else { silk[BACK] };
        assert!(ink[BACK] > already, "{}: {ink:?}", row.format);
        assert_eq!(openings, mask, "{}", row.format);
        assert_eq!(
            drawn_as(row, &entries, row.front).unwrap(),
            DrawnAs::Silkscreen(Some(Side::Bottom)),
            "{}",
            row.format
        );

        // The front ink is the front copper, in place of the file's own.
        let entries = format!("{}=none\n{}=copper-1", row.front, row.front_silk);
        let board = read(row, row.board, &entries).unwrap();
        let [copper, _, _] = counts(&board);
        assert!(copper[FRONT] > 0, "{}", row.format);
        assert!(!board.nets_stated, "{}: artwork has no net", row.format);
        let nets = board.copper.iter().filter(|item| {
            let (CopperItem::Track { layer, net, .. }
            | CopperItem::TrackArc { layer, net, .. }
            | CopperItem::Region { layer, net, .. }) = item
            else {
                return false;
            };
            is(&board.layers[*layer], LayerKind::Copper, Side::Top) && net.is_some()
        });
        assert_eq!(nets.count(), 0, "{}", row.format);
    }
}

#[test]
fn a_mask_becomes_artwork() {
    for row in &ROWS {
        let [_, silk, mask] = counts(&read(row, row.masked, "").unwrap());
        assert!(mask[FRONT] > 0, "{}", row.format);
        let mut entries = format!("{}=silkscreen-bottom", row.front_mask);
        let mut already = silk[BACK];
        if row.one_file_per_role {
            entries = format!("{}=none\n{entries}", row.back_silk);
            already = 0;
        }
        let [_, ink, openings] = counts(&read(row, row.masked, &entries).unwrap());
        assert_eq!(openings, [0, mask[BACK]], "{}", row.format);
        assert!(ink[BACK] > already, "{}: {ink:?}", row.format);
        assert_eq!(ink[FRONT], silk[FRONT], "{}", row.format);
    }
}

#[test]
fn a_layer_left_out_takes_only_its_own_objects() {
    for row in &ROWS {
        let [copper, silk, mask] = counts(&read(row, row.board, "").unwrap());
        for role in ["none", "left-out", "mechanical"] {
            let entries = format!("{}={role}", row.front);
            let after = counts(&read(row, row.board, &entries).unwrap());
            let back = if row.one_file_per_role {
                after[0][BACK]
            } else {
                copper[BACK]
            };
            assert_eq!(after, [[0, back], silk, mask], "{} {role}", row.format);
            assert_eq!(
                drawn_as(row, &entries, row.front).unwrap(),
                DrawnAs::LeftOut,
                "{} {role}",
                row.format
            );
        }
        let entries = format!("{}=none", row.front_silk);
        let [after, ink, _] = counts(&read(row, row.board, &entries).unwrap());
        assert_eq!(after, copper, "{}", row.format);
        assert!(ink[FRONT] < silk[FRONT], "{}", row.format);
        assert_eq!(ink[BACK], silk[BACK], "{}", row.format);
    }
}

#[test]
fn an_unknown_name_and_a_refused_outline_are_errors() {
    for row in &ROWS {
        let unknown = "No Such Layer=none";
        let why = read(row, row.board, unknown).unwrap_err();
        assert!(why.contains(row.unknown), "{}: {why}", row.format);
        let why = drawn_as(row, unknown, row.front).unwrap_err();
        let words = "layer mapping: no layer named No Such Layer";
        assert!(why.contains(words), "{}: {why}", row.format);
        let Some((edge, listing_too)) = row.edge else {
            continue;
        };
        let entry = format!("{edge}=silkscreen-top");
        let words = format!("layer mapping: {edge} is the board edge and keeps its role");
        let why = read(row, row.board, &entry).unwrap_err();
        assert!(why.contains(&words), "{}: {why}", row.format);
        if listing_too {
            let why = drawn_as(row, &entry, row.front).unwrap_err();
            assert!(why.contains(&words), "{}: {why}", row.format);
        }
    }
}
