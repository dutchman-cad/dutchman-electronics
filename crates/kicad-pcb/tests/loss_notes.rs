#![allow(clippy::unwrap_used)]
use board_model::{InputFormat, Severity};
use kicad_pcb::KiCad;

#[test]
fn feature_sweep_counts_non_geometric_losses() {
    let read = KiCad
        .read(include_bytes!("boards/k10-feature-sweep.kicad_pcb"))
        .unwrap();
    for bookkeeping in [
        "uuid",
        "tstamp",
        "partially represented",
        " record(s) (only modeled",
        "footprint attribute(s)",
        "embedded_fonts",
    ] {
        assert!(!read.notes.iter().any(|n| n.message.contains(bookkeeping)));
    }
    // The CC0 probe has one net-tie group and four locked drawing objects.
    for expected in [
        "1 net-tie pad group(s) (electrical grouping is not retained)",
        "4 locked flag(s) (editor state is not retained)",
    ] {
        assert!(
            read.notes
                .iter()
                .any(|n| n.severity == Severity::Info && n.message == expected),
            "{expected}: {:?}",
            read.notes
        );
    }
}

#[test]
fn unknown_footprint_children_are_counted() {
    let fixture = include_str!("boards/k10-feature-sweep.kicad_pcb");
    let changed = fixture.replacen(
        "(net_tie_pad_groups",
        "(future_setting yes) (future_setting no) (net_tie_pad_groups",
        1,
    );
    let read = KiCad.read(changed.as_bytes()).unwrap();
    assert!(read.notes.iter().any(|n| n.severity == Severity::Dropped
        && n.message == "2 footprint item(s) of kind \"future_setting\" (not read)"));
}
