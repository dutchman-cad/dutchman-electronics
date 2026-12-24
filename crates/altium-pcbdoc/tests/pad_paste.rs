//! Solder paste of pads: the settings of the board `paste` against its README.txt, and the pads of
//! `all-features` against the paste Gerbers Altium wrote for it.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use altium_pcbdoc::Altium;
use board_model::{
    Board, CopperItem, InputFormat, LayerMap, PadPaste, Point, ReadOutcome, Severity, Side,
};
use std::path::{Path, PathBuf};

fn boards() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards")
}

fn read(name: &str) -> Board {
    let bytes = std::fs::read(boards().join(name)).unwrap();
    Altium.read(&bytes).unwrap().board
}

/// The number, place, side, and hole of a pad.
fn pad(board: &Board, item: &CopperItem) -> Option<(Option<String>, Point, Option<Side>, bool)> {
    let (CopperItem::Pad {
        number,
        at,
        layer,
        hole,
        ..
    }
    | CopperItem::PolygonPad {
        number,
        at,
        layer,
        hole,
        ..
    }) = item
    else {
        return None;
    };
    Some((
        number.clone(),
        *at,
        board.layers[*layer].side,
        hole.is_some(),
    ))
}

fn near(a: PadPaste, b: PadPaste) -> bool {
    match (a, b) {
        (PadPaste::Rule(a), PadPaste::Rule(b)) | (PadPaste::Own(a), PadPaste::Own(b)) => {
            (a - b).abs() <= 0.001
        }
        (PadPaste::Off, PadPaste::Off) => true,
        _ => false,
    }
}

#[test]
fn each_pad_has_the_paste_its_readme_gives() {
    let board = read("paste.PcbDoc");
    let mut found = 0;
    for (i, item) in board.copper.iter().enumerate() {
        let Some((number, ..)) = pad(&board, item) else {
            continue;
        };
        let number = number.unwrap();
        let wanted = match number.as_str() {
            "1" | "2" | "A" => PadPaste::Rule(-0.05),
            "B" => PadPaste::Own(0.1),
            "C" => PadPaste::Off,
            other => panic!("{other}"),
        };
        let got = board.pad_paste[&i];
        assert!(near(got, wanted), "{number}: {got:?}");
        found += 1;
    }
    assert_eq!((found, board.pad_paste.len()), (5, 5));
    // README.txt, "Pad mask overrides": P7 has 0.05, the other surface pads follow the rule, 0,
    // and the paste of the three pads with a hole (P5, P6, and P8) is not read.
    let board = read("pad-mask-overrides.PcbDoc");
    let mut found = Vec::new();
    for (i, paste) in &board.pad_paste {
        let (number, ..) = pad(&board, &board.copper[*i]).unwrap();
        let number = number.unwrap();
        let wanted = if number == "P7" {
            PadPaste::Own(0.05)
        } else {
            PadPaste::Rule(0.0)
        };
        assert!(near(*paste, wanted), "{number}: {paste:?}");
        found.push(number);
    }
    found.sort();
    assert_eq!(found, ["P1", "P2", "P3", "P4", "P7"]);
}

#[test]
fn a_layer_mapping_keeps_the_paste_of_the_pads_it_leaves_alone() {
    let bytes = std::fs::read(boards().join("paste.PcbDoc")).unwrap();
    let mapped = |text: &str| {
        let mapping = LayerMap::parse(text).unwrap();
        Altium.read_mapped(&bytes, &mapping).unwrap()
    };
    let lost = |out: &ReadOutcome| {
        out.notes
            .iter()
            .filter(|n| n.message.contains("their solder paste was omitted"))
            .map(|n| (n.severity, n.message.clone()))
            .collect::<Vec<_>>()
    };
    // The number and paste of each pad that has a setting.
    let paste = |board: &Board| {
        let mut found: Vec<String> = board
            .pad_paste
            .iter()
            .map(|(i, paste)| {
                let (number, ..) = pad(board, &board.copper[*i]).unwrap();
                format!("{} {paste:?}", number.unwrap())
            })
            .collect();
        found.sort();
        found
    };
    let plain = paste(&read("paste.PcbDoc"));

    // README.txt, paste: the pads A, B, and C and both pads of R1 are surface pads on the top.
    let drawing = mapped("Top Overlay = silkscreen-top");
    assert_eq!(paste(&drawing.board), plain);
    assert!(lost(&drawing).is_empty());

    // A mapping that takes the pads off the copper leaves their paste without a pad.
    for role in ["silkscreen-top", "paste-top", "left-out"] {
        let gone = mapped(&format!("Top Layer = {role}"));
        assert!(gone.board.pad_paste.is_empty(), "{role}");
        assert_eq!(lost(&gone), [paste_lost(5)], "{role}");
    }
    // Every copper layer at once is no face, and no certain answer.
    let everywhere = mapped("Top Layer = copper-Multi-Layer");
    assert!(everywhere.board.pad_paste.is_empty());
    assert_eq!(lost(&everywhere), [paste_lost(5)]);

    // The other outer layer takes the paste along: the same settings and margins, on the bottom.
    let moved = mapped("Top Layer = copper-2");
    assert_eq!(paste(&moved.board), plain);
    assert!(lost(&moved).is_empty(), "{:?}", moved.notes);
    for i in moved.board.pad_paste.keys() {
        let (_, _, side, drilled) = pad(&moved.board, &moved.board.copper[*i]).unwrap();
        assert_eq!((side, drilled), (Some(Side::Bottom), false));
    }

    // The board has two copper layers, so the mapping has no other place to put a pad.
    let beyond = LayerMap::parse("Top Layer = copper-3").unwrap();
    assert!(Altium.read_mapped(&bytes, &beyond).is_err());
}

fn paste_lost(count: usize) -> (Severity, String) {
    (
        Severity::Dropped,
        format!("{count} pad(s) that the layer mapping changes: their solder paste was omitted"),
    )
}

/// `all-features` has 87 surface pads on the top and 20 on the bottom, pads with a hole, and two
/// inner layers. Every surface pad follows the board's rule of 0.
#[test]
fn paste_follows_the_side_a_mapping_puts_each_pad_on() {
    let bytes = std::fs::read(boards().join("all-features.PcbDoc")).unwrap();
    // How many pads with paste are on the top and on the bottom, and the notes on lost paste.
    let sides = |text: &str| {
        let mapping = LayerMap::parse(text).unwrap();
        let out = Altium.read_mapped(&bytes, &mapping).unwrap();
        let (mut top, mut bottom) = (0, 0);
        for (i, paste) in &out.board.pad_paste {
            assert!(near(*paste, PadPaste::Rule(0.0)), "{paste:?}");
            let (_, _, side, drilled) = pad(&out.board, &out.board.copper[*i]).unwrap();
            assert!(!drilled);
            match side {
                Some(Side::Top) => top += 1,
                Some(Side::Bottom) => bottom += 1,
                None => panic!("paste on a pad without a face"),
            }
        }
        let lost: Vec<(Severity, String)> = out
            .notes
            .iter()
            .filter(|n| n.message.contains("their solder paste was omitted"))
            .map(|n| (n.severity, n.message.clone()))
            .collect();
        (top, bottom, lost)
    };
    assert_eq!(sides("Top Overlay = silkscreen-top"), (87, 20, vec![]));
    // One side moves to the other, and both change places.
    assert_eq!(sides("Top Layer = copper-4"), (0, 107, vec![]));
    assert_eq!(sides("Bottom Layer = copper-1"), (107, 0, vec![]));
    assert_eq!(
        sides("Top Layer = copper-4\nBottom Layer = copper-1"),
        (20, 87, vec![])
    );
    // A pad on an inner layer has no paste, so nothing is lost.
    assert_eq!(sides("Top Layer = copper-2"), (0, 20, vec![]));
    assert_eq!(sides("Bottom Layer = copper-3"), (87, 0, vec![]));
    // Only the side that leaves the copper loses its paste.
    assert_eq!(
        sides("Bottom Layer = silkscreen-bottom"),
        (87, 0, vec![paste_lost(20)])
    );
    // The pads through the board have no paste setting, wherever the mapping puts them.
    assert_eq!(sides("Multi-Layer = copper-1"), (87, 20, vec![]));
}

/// A board read with no mapping, or with one that names no copper, keeps every paste setting at
/// the same pad.
#[test]
fn a_mapping_of_no_copper_leaves_the_board_as_it_was() {
    for (file, overlay) in [
        ("paste.PcbDoc", "Top Overlay = silkscreen-top"),
        ("all-features.PcbDoc", "Bottom Overlay = silkscreen-bottom"),
    ] {
        let bytes = std::fs::read(boards().join(file)).unwrap();
        let mapping = LayerMap::parse(overlay).unwrap();
        let mapped = Altium.read_mapped(&bytes, &mapping).unwrap().board;
        let plain = read(file);
        assert_eq!(mapped.pad_paste, plain.pad_paste, "{file}");
        assert_eq!(mapped.copper, plain.copper, "{file}");
    }
}

/// The places where a Gerber file flashes an aperture. Altium writes these files in millimeters
/// with five decimals (`%FSLAX45Y45*%`, `%MOMM*%`), and a coordinate that stays is left out.
fn flashes(name: &str) -> Vec<Point> {
    let folder = boards().join("../../../gerber/tests/boards/altium-all-features");
    let text = std::fs::read_to_string(folder.join(name)).unwrap();
    assert!(text.contains("%FSLAX45Y45*%") && text.contains("%MOMM*%"));
    let mut at = Point { x: 0.0, y: 0.0 };
    let mut found = Vec::new();
    for line in text.lines().filter(|l| l.starts_with(['X', 'Y', 'D'])) {
        let line = line.trim_end_matches('*');
        let (place, code) = line.split_once('D').unwrap_or((line, ""));
        let (x, y) = place.split_once('Y').unwrap_or((place, ""));
        if let Some(x) = x.strip_prefix('X') {
            at.x = x.parse::<f64>().unwrap() / 1e5;
        }
        if !y.is_empty() {
            at.y = y.parse::<f64>().unwrap() / 1e5;
        }
        if code == "03" {
            found.push(at);
        }
    }
    found
}

#[test]
fn altium_opens_the_paste_over_every_pad_without_a_hole() {
    let board = read("all-features.PcbDoc");
    // On the top, Altium draws its two custom pads as regions and flashes the others.
    for (side, name, count, drawn) in [
        (Side::Top, "all-features_Paste_Top.gbr", 87, 2),
        (Side::Bottom, "all-features_Paste_Bot.gbr", 20, 0),
    ] {
        let mut left = flashes(name);
        assert_eq!(left.len(), count - drawn, "{name}");
        let mut pads = 0;
        let mut others = 0;
        for (i, item) in board.copper.iter().enumerate() {
            let Some((_, at, on, drilled)) = pad(&board, item) else {
                continue;
            };
            if drilled || on != Some(side) {
                assert!(!drilled || !board.pad_paste.contains_key(&i));
                continue;
            }
            assert!(near(board.pad_paste[&i], PadPaste::Rule(0.0)), "{item:?}");
            pads += 1;
            let flash = left
                .iter()
                .position(|p| (p.x - at.x).abs() <= 0.001 && (p.y - at.y).abs() <= 0.001);
            match flash {
                Some(flash) => {
                    left.remove(flash);
                }
                None => others += 1,
            }
        }
        assert_eq!((pads, others, left.len()), (count, drawn, 0), "{name}");
    }
}
