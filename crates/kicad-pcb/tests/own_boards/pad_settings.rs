//! `k10-pad-settings`: one setting for each pad, on the front and on the back.
use super::*;
use board_model::{PadConnection, PadPaste, PadShape, PadZone, Side};

const BOARD: &[u8] = include_bytes!("../boards/k10-pad-settings.kicad_pcb");

/// The size of the paste opening of a 3 x 2 pad.
fn opening(paste: PadPaste) -> (f64, f64) {
    let (expansion, ratio) = match paste {
        PadPaste::Rule(e) | PadPaste::Own(e) => (e, 0.0),
        PadPaste::Scaled {
            expansion, ratio, ..
        } => (expansion, ratio),
        PadPaste::Off => panic!("the pad has no paste"),
    };
    let grown = |size: f64| size + 2.0 * (expansion + ratio * size);
    (grown(3.0), grown(2.0))
}

#[test]
fn each_pad_has_its_own_setting_and_no_other() {
    let out = design(BOARD);
    assert_eq!(out.board.copper.len(), 20);
    assert!(near(out.board.solder_mask_expansion.unwrap_or(0.0), 0.0));
    let none = PadZone::default();
    let relief = Some(PadConnection::Relief);
    // The mask margin, the size of the paste, and what the pad says to a zone.
    let expected: [(Option<f64>, (f64, f64), PadZone); 10] = [
        (Some(0.1), (3.0, 2.0), none),
        (None, (2.9, 1.9), none),
        (None, (2.4, 1.6), none),
        (None, (2.3, 1.5), none),
        (
            None,
            (3.0, 2.0),
            PadZone {
                clearance: Some(0.3),
                ..none
            },
        ),
        (
            None,
            (3.0, 2.0),
            PadZone {
                connection: relief,
                ..none
            },
        ),
        (
            None,
            (3.0, 2.0),
            PadZone {
                thermal_gap: Some(0.35),
                ..none
            },
        ),
        (
            None,
            (3.0, 2.0),
            PadZone {
                spoke_width: Some(0.45),
                ..none
            },
        ),
        (
            None,
            (3.0, 2.0),
            PadZone {
                spoke_angle: Some(45.0),
                ..none
            },
        ),
        (
            None,
            (3.0, 2.0),
            PadZone {
                connection: relief,
                spoke_width: Some(0.45),
                thermal_gap: Some(0.35),
                ..none
            },
        ),
    ];
    for (part, y, side) in [("U1", 6.0, Side::Top), ("U2", 14.0, Side::Bottom)] {
        let mut x = 0.0;
        for (i, (margin, (paste_x, paste_y), zone)) in expected.iter().enumerate() {
            x += 4.5;
            let name = (i + 1).to_string();
            let (index, item) = pad(&out, part, &name);
            let CopperItem::Pad {
                layer: l,
                at,
                shape,
                size_x,
                size_y,
                hole: None,
                mask_expansion,
                tented,
                ..
            } = item
            else {
                panic!("{part} {name}: {item:?}");
            };
            assert!(same(*at, p(x, y)), "{part} {name}: {at:?}");
            assert_eq!(out.board.layers[*l].side, Some(side));
            assert!(near(*size_x, 3.0) && near(*size_y, 2.0));
            assert!(
                matches!(shape, PadShape::RoundedRectangle { radius_ratio } if near(*radius_ratio, 0.25))
            );
            assert_eq!(*tented, [None, None], "{part} {name}");
            assert_eq!(*mask_expansion, [*margin; 2], "{part} {name}");
            let paste = opening(out.board.pad_paste[&index]);
            assert!(
                near(paste.0, *paste_x) && near(paste.1, *paste_y),
                "{part} {name}: {paste:?}"
            );
            let own = out.board.zone_settings.pads.get(&index);
            assert_eq!(own.copied().unwrap_or_default(), *zone, "{part} {name}");
        }
    }
}
