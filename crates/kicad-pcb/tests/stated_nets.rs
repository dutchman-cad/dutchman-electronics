//! Whether a KiCad board says of every piece of copper which net it is on (`Board::nets_stated`).
//! The boards are ours; each README.txt beside them gives the nets and the numbers. KiCad's own
//! ODB++ export of `k10-one-resistor` lists its two pads under `NET $NONE$`
//! (`crates/odbpp/tests/boards/k10-one-resistor`).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::{Board, CopperItem, InputFormat, LayerMap};
use kicad_pcb::KiCad;

fn text(name: &str) -> String {
    let boards = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards");
    std::fs::read_to_string(boards.join(format!("{name}.kicad_pcb"))).unwrap()
}

fn read(text: &str) -> Board {
    KiCad.read(text.as_bytes()).unwrap().board
}

/// The board after replacing text that it must hold.
fn changed(name: &str, from: &str, to: &str) -> Board {
    let text = text(name);
    assert!(text.contains(from), "{name}: {from}");
    read(&text.replace(from, to))
}

#[test]
fn pads_and_zones_without_a_net_token_are_on_no_net() {
    let board = read(&text("k10-one-resistor"));
    let mut places = Vec::new();
    for item in &board.copper {
        let CopperItem::Pad { at, net, .. } = item else {
            panic!("{item:?}")
        };
        assert_eq!(net, &None);
        assert!((at.y + 115.0).abs() < 0.001);
        places.push(at.x);
    }
    places.sort_by(f64::total_cmp);
    assert_eq!(places.len(), 2);
    assert!((places[0] - 124.2).abs() < 0.001 && (places[1] - 125.8).abs() < 0.001);
    assert!(board.nets_stated);

    let board = read(&text("k10-footprint-zone"));
    let pours = board
        .copper
        .iter()
        .filter(|c| matches!(c, CopperItem::Region { net: None, .. }));
    assert_eq!(pours.count(), 2);
    assert!(board.nets_stated);
}

#[test]
fn a_board_that_names_every_net_states_them() {
    for name in ["k10-one-track-arc-via", "k10-zone-thermal"] {
        assert!(read(&text(name)).nets_stated, "{name}");
    }
    // A pad that loses its token is on no net.
    let board = changed("k10-zone-thermal", "\t\t\t(net \"GND\")\n", "");
    assert!(board.nets_stated);
    let mut pads = board
        .copper
        .iter()
        .filter(|c| matches!(c, CopperItem::Pad { .. }));
    assert_eq!(pads.next().unwrap().net(), None);
}

#[test]
fn what_our_boards_do_not_show_is_not_stated() {
    // A version whose missing tokens no board of ours explains.
    assert!(!read(&text("one-resistor")).nets_stated);
    // Shapes drawn on copper.
    assert!(!read(&text("k10-copper-shapes")).nets_stated);
    // A track or a via without its token, and a pad whose token holds no name.
    for net in ["\t\t(net \"SIG\")\n", "\t\t(net \"GND\")\n"] {
        assert!(!changed("k10-one-track-arc-via", net, "").nets_stated);
    }
    let empty = changed(
        "k10-zone-thermal",
        "\t\t\t(net \"GND\")\n",
        "\t\t\t(net \"\")\n",
    );
    assert!(!empty.nets_stated);
    // Artwork mapped to copper has no net of its own.
    let mapping = LayerMap::parse("F.Fab = silkscreen-top").unwrap();
    let mapped = KiCad.read_mapped(text("k10-one-resistor").as_bytes(), &mapping);
    assert!(!mapped.unwrap().board.nets_stated);
}
