//! A design read of a Gerber set with a layer mapping: files with a role move after the read, and
//! two files can have one role.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use board_model::{Board, CopperItem, LayerKind, LayerMap, Side};
use gerber::{read_set_for_design, read_set_for_design_mapped, read_set_mapped, SetFile};

/// A layer file, in mm with six decimals, with this function and these commands.
fn file(name: &str, function: &str, commands: &str) -> SetFile {
    let text = format!(
        "%TF.FileFunction,{function}*%\n%FSLAX46Y46*%\n%MOMM*%\n%LPD*%\nG01*\n%ADD10C,0.5*%\n\
         %ADD11R,1X1*%\n{commands}M02*\n"
    );
    SetFile {
        name: name.into(),
        bytes: text.into_bytes(),
    }
}

/// A line 0.5 mm wide on this net, from (10, y) to (20, y), all in mm.
fn track(net: &str, y: u32) -> String {
    format!("%TO.N,{net}*%\nD10*\nX10000000Y{y}000000D02*\nX20000000Y{y}000000D01*\n%TD.N*%\n")
}

const SQUARE: &str = "D10*\nX0Y0D02*\nX30000000D01*\nY30000000D01*\nX0D01*\nY0D01*\n";
const PAD: &str = "D11*\nX5000000Y5000000D03*\n";

/// Two copper layers with a net each, a front mask that opens one pad, and front ink.
fn set(back: u32) -> Vec<SetFile> {
    vec![
        file(
            "top.gbr",
            "Copper,L1,Top",
            &format!("{}{PAD}", track("A", 10)),
        ),
        file("bottom.gbr", "Copper,L2,Bot", &track("B", back)),
        file("mask.gbr", "Soldermask,Top", PAD),
        file("ink.gbr", "Legend,Top", "D10*\nX25000000Y25000000D03*\n"),
        file("paste.gbr", "Paste,Top", PAD),
        file("user.gbr", "Other,User", "D10*\nX26000000Y5000000D03*\n"),
        file("edge.gbr", "Profile,NP", SQUARE),
    ]
    .into_iter()
    .map(|mut f| {
        if f.name == "mask.gbr" {
            let text = String::from_utf8(f.bytes).unwrap();
            f.bytes = format!("%TF.FilePolarity,Negative*%\n{text}").into_bytes();
        }
        f
    })
    .collect()
}

fn read(back: u32, map: &str) -> Result<Board, String> {
    let map = LayerMap::parse(map).unwrap();
    read_set_for_design_mapped("top.gbr", &set(back), &map)
        .map(|out| out.board)
        .map_err(|e| e.to_string())
}

fn named(board: &Board, name: &str) -> usize {
    board.layers.iter().position(|l| l.name == name).unwrap()
}

fn areas(board: &Board, layer: usize) -> usize {
    let on =
        |item: &&CopperItem| matches!(item, CopperItem::Region { layer: at, .. } if *at == layer);
    board.copper.iter().filter(on).count()
}

fn pads(board: &Board) -> usize {
    let pad = |item: &&CopperItem| matches!(item, CopperItem::PolygonPad { .. });
    board.copper.iter().filter(pad).count()
}

fn drawings(board: &Board, name: &str) -> usize {
    use board_model::Graphic;
    let layer = named(board, name);
    let on = |g: &&Graphic| {
        let (Graphic::Line { layer: at, .. }
        | Graphic::Arc { layer: at, .. }
        | Graphic::Path { layer: at, .. }
        | Graphic::Area { layer: at, .. }) = g;
        *at == layer
    };
    board.graphics.iter().filter(on).count()
}

#[test]
fn an_empty_mapping_is_the_plain_design() {
    let plain = read_set_for_design("top.gbr", &set(20)).unwrap().board;
    assert_eq!(read(20, "").unwrap(), plain);
}

#[test]
fn two_copper_files_join_and_a_short_between_two_nets_is_named() {
    let plain = read(20, "").unwrap();
    let out = read(20, "bottom.gbr=copper-1").unwrap();
    let (top, bottom) = (named(&out, "top.gbr"), named(&out, "bottom.gbr"));
    assert_eq!(areas(&out, bottom), 0);
    assert_eq!(areas(&out, top), areas(&plain, top) + areas(&plain, bottom));
    assert_eq!(out.layers, plain.layers);
    assert_eq!(pads(&out), pads(&plain));

    // The two tracks lie over each other.
    let map = LayerMap::parse("bottom.gbr=copper-1").unwrap();
    let joined = read_set_for_design_mapped("top.gbr", &set(10), &map).unwrap();
    let words = "top.gbr and bottom.gbr are one copper layer now, and copper of the nets A and B";
    assert!(joined.notes.iter().any(|n| n.message.contains(words)));
    // A package has one file for each role.
    let map = LayerMap::parse("bottom.gbr=copper-1").unwrap();
    let why = read_set_mapped("top.gbr", &set(20), &map).unwrap_err();
    assert!(why.to_string().contains("copper layer L1"), "{why}");
}

/// The mask tells which flashes are pads, and still does when it is drawn as ink.
#[test]
fn a_mask_that_moves_leaves_the_pads() {
    let plain = read(20, "").unwrap();
    assert_eq!((pads(&plain), plain.mask_openings.len()), (1, 1));
    let out = read(20, "mask.gbr=silkscreen-top").unwrap();
    assert_eq!(out.copper, plain.copper);
    assert!(out.mask_openings.is_empty());
    assert_eq!(drawings(&out, "ink.gbr"), 2);
    assert_eq!(out.layers, plain.layers);
}

#[test]
fn the_paste_of_the_pads_goes_with_its_file() {
    let plain = read(20, "").unwrap();
    // The opening is the pad's own shape, so it is a setting of the pad.
    assert_eq!(drawings(&plain, "paste.gbr"), 0);
    let out = read(20, "paste.gbr=silkscreen-top").unwrap();
    assert_eq!(drawings(&out, "ink.gbr"), 2);
    assert_eq!(out.copper, plain.copper);
    assert!(out
        .pad_paste
        .values()
        .all(|paste| *paste == board_model::PadPaste::Off));
}

#[test]
fn a_file_without_a_role_is_what_the_mapping_calls_it() {
    // No file is the back legend yet.
    let out = read(20, "user.gbr=silkscreen-bottom").unwrap();
    let layer = &out.layers[named(&out, "user.gbr")];
    assert_eq!(
        (layer.kind, layer.side),
        (LayerKind::Silkscreen, Some(Side::Bottom))
    );
    assert_eq!(drawings(&out, "user.gbr"), 1);
    // The front legend is there, so the drawing joins it.
    let out = read(20, "user.gbr=silkscreen-top").unwrap();
    assert_eq!(drawings(&out, "ink.gbr"), 2);
    assert_eq!(drawings(&out, "user.gbr"), 0);
    // A third copper file makes the stack larger.
    let out = read(20, "bottom.gbr=copper-3\nuser.gbr=copper-2").unwrap();
    let sides: Vec<_> = out.layers.iter().take(3).map(|l| l.side).collect();
    assert_eq!(sides, [Some(Side::Top), None, Some(Side::Bottom)]);
    assert_eq!(out.layers[2].name, "bottom.gbr");
    assert_eq!(areas(&out, 2), 1);
}

/// `none` leaves the copper layer of the file empty, and the stack as it is.
#[test]
fn a_copper_file_left_out_keeps_the_stack() {
    let plain = read(20, "").unwrap();
    let out = read(20, "bottom.gbr=none").unwrap();
    assert_eq!(out.layers, plain.layers);
    assert_eq!(areas(&out, named(&out, "bottom.gbr")), 0);
    assert_eq!(areas(&out, 0), areas(&plain, 0));
}
