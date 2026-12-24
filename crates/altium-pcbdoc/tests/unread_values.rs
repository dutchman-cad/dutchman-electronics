//! Test boards with a few bytes changed: what the reader cannot keep must be said.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

use altium_pcbdoc::Altium;
use board_model::{CopperItem, InputFormat, Note, ReadOutcome, Severity};
use std::io::{Cursor, Read, Write};

/// Test board `name` with each stream of `paths` changed by `change`.
fn changed(name: &str, paths: &[&str], mut change: impl FnMut(&str, &mut Vec<u8>)) -> ReadOutcome {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards")
        .join(name);
    let mut container = cfb::CompoundFile::open(Cursor::new(std::fs::read(path).unwrap())).unwrap();
    for &stream in paths {
        let mut data = Vec::new();
        container
            .open_stream(stream)
            .unwrap()
            .read_to_end(&mut data)
            .unwrap();
        change(stream, &mut data);
        container
            .create_stream(stream)
            .unwrap()
            .write_all(&data)
            .unwrap();
    }
    container.flush().unwrap();
    Altium.read(&container.into_inner().into_inner()).unwrap()
}

/// The one note that holds `words`.
fn note<'a>(out: &'a ReadOutcome, words: &str) -> &'a Note {
    let found: Vec<&Note> = out
        .notes
        .iter()
        .filter(|n| n.message.contains(words))
        .collect();
    assert_eq!(found.len(), 1, "{words}: {:?}", out.notes);
    found[0]
}

#[test]
fn a_plane_without_a_split_plane_record_is_named_as_omitted() {
    let out = changed(
        "four-layer-planes.PcbDoc",
        &["/Polygons6/Data"],
        |_, data| {
            data.clear();
        },
    );
    assert!(!out
        .board
        .copper
        .iter()
        .any(|c| matches!(c, CopperItem::Region { .. })));
    let bare = note(&out, "internal plane(s) is omitted");
    assert_eq!(bare.severity, Severity::Dropped);
    assert!(
        bare.message.contains("Layer 1 and Layer 2"),
        "{}",
        bare.message
    );
    assert!(!out.notes.iter().any(|n| n.message.contains("already show")));
}

/// The start of each record of `/Vias6/Data` after its type and length: every via body.
fn via_bodies(data: &[u8]) -> Vec<usize> {
    let mut at = 0;
    let mut bodies = Vec::new();
    while at + 5 <= data.len() {
        let len = u32::from_le_bytes(data[at + 1..at + 5].try_into().unwrap()) as usize;
        bodies.push(at + 5);
        at += 5 + len;
    }
    bodies
}

fn via_spans(out: &ReadOutcome) -> Vec<Option<(usize, usize)>> {
    out.board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Via { layers, .. } => Some(*layers),
            _ => None,
        })
        .collect()
}

#[test]
fn a_via_that_ends_on_a_plane_keeps_its_span() {
    let out = changed("four-layer-planes.PcbDoc", &["/Vias6/Data"], |_, data| {
        let first = via_bodies(data)[0];
        data[first + 30] = 39;
    });
    let plane = out
        .board
        .layers
        .iter()
        .position(|l| l.name == "Layer 1")
        .unwrap();
    assert_eq!(via_spans(&out)[0], Some((0, plane)));
    assert!(!out
        .notes
        .iter()
        .any(|n| n.message.contains("not a copper layer of the stack")));
}

/// `four-layer-planes` states `DIELTYPE=2` and a loss tangent of 0.020 for its prepregs.
#[test]
fn the_stack_keeps_the_prepregs_and_their_loss_tangent() {
    let out = changed("four-layer-planes.PcbDoc", &[], |_, _| {});
    let prepregs: Vec<_> = out
        .board
        .strata
        .iter()
        .filter(|s| s.dielectric_type.as_deref() == Some("prepreg"))
        .collect();
    assert!(!prepregs.is_empty());
    assert!(
        prepregs.iter().any(|s| s.loss_tangent == Some(0.02)),
        "{prepregs:?}"
    );
}

/// The blocks of the first pad record of `/Pads6/Data` that has a layer table: where the
/// geometry block and the table start.
fn pad_with_table(data: &[u8], multi_layer: bool) -> (usize, usize) {
    let mut at = 0;
    while at < data.len() {
        at += 1;
        let mut blocks = [(0, 0); 6];
        for block in &mut blocks {
            let len = u32::from_le_bytes(data[at..at + 4].try_into().unwrap()) as usize;
            *block = (at + 4, len);
            at += 4 + len;
        }
        let ((geometry, _), (table, len)) = (blocks[4], blocks[5]);
        if len >= 651 && (data[geometry] == 74) == multi_layer {
            return (geometry, table);
        }
    }
    panic!("no pad with a layer table");
}

/// A Multi-Layer pad of `pad-shapes`, made a plain round full stack whose 29 mid layers are
/// 1.000 across while blocks 4's three sizes stay as they are.
#[test]
fn a_full_stack_with_its_own_inner_sizes_is_noted() {
    // `pad-shapes` has no mid layers, so the pad goes onto the four-layer board.
    let mut record = Vec::new();
    changed("pad-shapes.PcbDoc", &["/Pads6/Data"], |_, data| {
        let (_, table) = pad_with_table(data, true);
        let mut at = 0;
        while record.is_empty() {
            let start = at;
            at += 1;
            for _ in 0..6 {
                let len = u32::from_le_bytes(data[at..at + 4].try_into().unwrap()) as usize;
                at += 4 + len;
            }
            if (start..at).contains(&table) {
                record = data[start..at].to_vec();
            }
        }
    });
    let out = changed("four-layer.PcbDoc", &["/Pads6/Data"], |_, data| {
        *data = record.clone();
        let (geometry, table) = pad_with_table(data, true);
        data[geometry + 3..geometry + 5].fill(0xff);
        data[geometry + 7..geometry + 9].fill(0xff);
        data[geometry + 49..geometry + 52].fill(1);
        data[geometry + 62] = 2;
        for entry in data[table..table + 232].chunks_mut(4) {
            entry.copy_from_slice(&393_701_i32.to_le_bytes());
        }
        data[table + 232..table + 261].fill(1);
        data[table + 532..table + 564].fill(1);
        data[table + 564..table + 596].fill(0);
        data[table + 640] = 1;
    });
    note(&out, "have a middle size or shape of their own");
}

#[test]
fn a_rounded_pad_with_another_shape_at_the_end_of_its_table_is_noted() {
    let out = changed("pad-shapes.PcbDoc", &["/Pads6/Data"], |_, data| {
        let (geometry, table) = pad_with_table(data, true);
        data[geometry + 62] = 1;
        data[table + 563] = 1;
        data[table + 595] = 100;
    });
    note(&out, "likely a bottom shape of their own");
}

#[test]
fn a_via_with_other_diameters_on_some_layers_is_noted() {
    let out = changed("vias-sizes.PcbDoc", &["/Vias6/Data"], |_, data| {
        let first = via_bodies(data)[0];
        for size in data[first + 79..first + 203].chunks_mut(4) {
            size.copy_from_slice(&472_441_i32.to_le_bytes());
        }
    });
    note(&out, "1 via(s) hold diameters that differ");
}

#[test]
fn a_via_whose_second_mask_expansion_differs_is_noted() {
    let out = changed("vias-tenting.PcbDoc", &["/Vias6/Data"], |_, data| {
        // The first via with a Manual expansion.
        let manual = via_bodies(data)
            .into_iter()
            .find(|&body| data[body + 66] == 2)
            .unwrap();
        data[manual + 242..manual + 246].copy_from_slice(&(-39_370_i32).to_le_bytes());
    });
    note(&out, "1 via(s) hold a second solder mask expansion");
}

#[test]
fn a_text_of_an_unknown_kind_is_noted() {
    let out = changed("one-text.PcbDoc", &["/Texts6/Data"], |_, data| {
        data[5 + 43] = 2;
    });
    note(&out, "neither stroke nor TrueType");
}

/// The first two pads of `pad-shapes-custom` moved to Multi-Layer; their shapes stay on layer 1.
#[test]
fn a_pad_whose_custom_shape_is_on_another_layer_is_noted() {
    let out = changed("pad-shapes-custom.PcbDoc", &["/Pads6/Data"], |_, data| {
        let mut at = 0;
        for _ in 0..2 {
            at += 1;
            for block in 0..6 {
                let len = u32::from_le_bytes(data[at..at + 4].try_into().unwrap()) as usize;
                if block == 4 {
                    data[at + 4] = 74;
                }
                at += 4 + len;
            }
        }
    });
    note(
        &out,
        "2 pad(s) are named by a copper region on a layer other than their own",
    );
}

#[test]
fn a_pad_with_an_unknown_paste_mode_is_noted() {
    let out = changed("pad-shapes.PcbDoc", &["/Pads6/Data"], |_, data| {
        let (geometry, _) = pad_with_table(data, true);
        data[geometry + 101] = 7;
    });
    note(
        &out,
        "1 pad(s) have a solder paste setting of a kind that is not read",
    );
}

/// Sets the vertex count of region record `n` (from 0) of `/Regions6/Data`.
fn set_region_vertices(data: &mut [u8], n: usize, vertices: u32) {
    let u32_at =
        |data: &[u8], at: usize| u32::from_le_bytes(data[at..at + 4].try_into().unwrap()) as usize;
    let mut at = 0;
    for _ in 0..n {
        at += 5 + u32_at(data, at + 1);
    }
    // A type byte and a length, 18 bytes, the text with its length, then the count.
    let text = at + 5 + 18;
    let count = text + 4 + u32_at(data, text);
    data[count..count + 4].copy_from_slice(&vertices.to_le_bytes());
}

fn poured(out: &ReadOutcome) -> usize {
    out.board
        .copper
        .iter()
        .filter(|item| matches!(item, CopperItem::Region { .. }))
        .count()
}

#[test]
fn an_unreadable_region_is_noted_with_its_layer_and_the_net_of_its_polygon() {
    let out = changed("small-board.PcbDoc", &["/Regions6/Data"], |_, data| {
        set_region_vertices(data, 1, 100_001);
    });
    let found = note(&out, "could not be read");
    assert_eq!(found.severity, Severity::Dropped);
    assert_eq!(
        found.message,
        "/Regions6/Data: 1 region(s) could not be read and are omitted: region 2 (Bottom Layer, \
         net \"GND\", byte 1516) has 100001 vertices, more than 100000"
    );
    // The pour of the other face is read.
    assert_eq!(poured(&out), 1);
}

#[test]
fn an_unreadable_region_is_noted_with_its_own_net() {
    let whole = changed("teardrops.PcbDoc", &[], |_, _| {});
    let out = changed("teardrops.PcbDoc", &["/Regions6/Data"], |_, data| {
        set_region_vertices(data, 0, u32::MAX);
    });
    assert_eq!(
        note(&out, "could not be read").message,
        "/Regions6/Data: 1 region(s) could not be read and are omitted: region 1 (Top Layer, net \
         \"SIG\", byte 0) has 4294967295 vertices, more than 100000"
    );
    assert_eq!(poured(&out) + 1, poured(&whole));
}

#[test]
fn an_unreadable_region_with_no_net_or_a_broken_one_says_so() {
    // Bytes 3..5 of the body are the net index: none on this board, then one that is not there.
    for (index, words) in [
        (u16::MAX, "(Top Layer, no net, byte 0)"),
        (42, "(Top Layer, a net that the file does not name, byte 0)"),
    ] {
        let out = changed("one-region.PcbDoc", &["/Regions6/Data"], |_, data| {
            data[8..10].copy_from_slice(&index.to_le_bytes());
            set_region_vertices(data, 0, u32::MAX);
        });
        assert!(note(&out, "could not be read").message.contains(words));
        assert_eq!(poured(&out), 0);
    }
}
