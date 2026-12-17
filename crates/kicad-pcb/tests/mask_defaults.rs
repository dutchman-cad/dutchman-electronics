//! We pin the mask default measured through KiCad 10.0.8 on our CC0 drill probe.
use board_model::{CopperItem, InputFormat};
use kicad_pcb::KiCad;

#[test]
fn omitted_mask_clearance_preserves_measured_radius() -> Result<(), Box<dyn std::error::Error>> {
    let source = include_bytes!("boards/silk-clip-drill.kicad_pcb");
    let outcome = KiCad.read(source)?;
    let expansion = outcome
        .board
        .solder_mask_expansion
        .ok_or("missing default")?;
    assert_eq!(expansion, 0.0);
    let pad = outcome
        .board
        .copper
        .iter()
        .find_map(|item| match item {
            CopperItem::Pad {
                at, size_x, size_y, ..
            } => Some((at, size_x, size_y)),
            _ => None,
        })
        .ok_or("missing round pad")?;
    assert!((pad.0.x - 125.0).abs() < 0.001);
    assert!((pad.0.y + 115.0).abs() < 0.001);
    // We measured zero expansion and a 1.8 mm pad. Polygon bounds are inset by
    // chord sampling; the underlying mask radius remains 0.9 mm, not 1.0 mm.
    assert!((pad.1 / 2.0 + expansion - 0.9).abs() < 0.001);
    assert!((pad.2 / 2.0 + expansion - 0.9).abs() < 0.001);
    Ok(())
}

#[test]
fn explicit_mask_clearance_still_wins() -> Result<(), Box<dyn std::error::Error>> {
    let original = include_str!("boards/silk-clip-drill.kicad_pcb");
    for margin in [0.0, 0.07] {
        let source = original.replacen(
            "(general (thickness 1.6))",
            &format!("(general (thickness 1.6)) (setup (pad_to_mask_clearance {margin}))"),
            1,
        );
        let outcome = KiCad.read(source.as_bytes())?;
        assert_eq!(outcome.board.solder_mask_expansion, Some(margin));
    }
    Ok(())
}
