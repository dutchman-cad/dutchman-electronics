#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
#![cfg(feature = "kicad")]

use dutchman_electronics::{
    board_model::InputFormat,
    kicad_pcb::KiCad,
    standard::{Recognizer, Standard},
};

// Our synthetic header: five positions 1.27 mm apart, with pad rows 3.9 mm apart.
fn header(name: &str, value: &str, turned: bool) -> Standard {
    let pads: String = (0..5)
        .flat_map(|i| [-1.95, 1.95].map(|y| (f64::from(i) * 1.27, y)))
        .enumerate()
        .map(|(i, (x, y))| {
            let (x, y, w, h) = if turned {
                (y, -x, 2.4, 0.74)
            } else {
                (x, y, 0.74, 2.4)
            };
            format!(
                "(pad \"{}\" smd rect (at {x} {y}) (size {w} {h}) (layers \"F.Cu\"))",
                i + 1
            )
        })
        .collect();
    let text = format!(
        "(kicad_pcb (version 20240108) (general (thickness 1.6))
         (layers (0 \"F.Cu\" signal) (31 \"B.Cu\" signal) (44 \"Edge.Cuts\" user))
         (footprint \"{name}\" (layer \"F.Cu\") (at 10 10)
           (property \"Reference\" \"J1\" (at 0 0) (layer \"F.SilkS\"))
           (property \"Value\" \"{value}\" (at 0 0) (layer \"F.SilkS\")) {pads})
         (gr_rect (start 0 0) (end 30 30) (layer \"Edge.Cuts\")))"
    );
    let board = KiCad.read(text.as_bytes()).unwrap().board;
    Recognizer::new(&board)
        .recognize(&board.components[0])
        .unwrap()
}

#[test]
fn explicit_shroud_names_and_values_select_the_keyed_box() {
    for name in [
        "Shrouded_2x05",
        "Box_Header",
        "IDC-Header",
        "FTSH-105-01-L-DV-K",
    ] {
        for turned in [false, true] {
            for (footprint, value) in [(name, ""), ("PinHeader_2x05_P1.27mm_SMD", name)] {
                let found = header(footprint, value, turned);
                assert_eq!(
                    found.package,
                    "2x5 shrouded surface-mount pin header, 1.27 mm"
                );
                assert_eq!(found.body.len(), 6);
                assert_eq!(found.body[0].openings.len(), 10);
                assert_eq!(found.leads.len(), 20);
                assert_eq!(found.leads_look.color, "#d6bd78");
                assert_eq!(found.height(), 5.0);
                for solids in [&found.body, &found.leads] {
                    board_step::solids(solids, "header", "header").unwrap();
                }
                // The split long wall leaves a 2.0 mm keying slot up to the rim.
                let plastic = |u: f64, v: f64, z: f64| {
                    let (x, y) = if turned {
                        (-v, 2.54 + u)
                    } else {
                        (2.54 + u, v)
                    };
                    found.body.iter().any(|solid| {
                        let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
                        for segment in &solid.outline.segments {
                            if let dutchman_electronics::board_model::Segment::Line {
                                from, ..
                            } = segment
                            {
                                lo[0] = lo[0].min(from.x);
                                lo[1] = lo[1].min(from.y);
                                hi[0] = hi[0].max(from.x);
                                hi[1] = hi[1].max(from.y);
                            }
                        }
                        x > lo[0]
                            && x < hi[0]
                            && y > lo[1]
                            && y < hi[1]
                            && z > solid.from
                            && z < solid.to
                    })
                };
                assert!(!plastic(0.0, 2.2, 3.0), "the keying slot is open");
                assert!(plastic(1.5, 2.2, 3.0), "the wall stands beside the slot");
                assert!(
                    !plastic(0.0, 0.0, 3.0),
                    "the cavity is open above the floor"
                );
                let pin = &found.leads[0];
                assert_eq!((pin.from, pin.to), (0.2, 4.5));
                let tail = &found.leads[1];
                assert_eq!((tail.from, tail.to), (0.0, 0.2));
            }
        }
    }
}

#[test]
fn swd_and_unkeyed_ftsh_keep_the_existing_plain_header() {
    for name in [
        "PinHeader_2x05_P1.27mm_SMD",
        "FTSH-105-01-L-DV",
        "SWD",
        "SWD_Header",
    ] {
        for value in ["", "SWD", "10 pins"] {
            let found = header(name, value, false);
            assert_eq!(found.package, "2x5 surface-mount pin header, 1.27 mm");
            assert_eq!(found.body.len(), 1);
            assert_eq!(found.leads_look.color, "#d6bd78");
            // The height is that of the plastic; the pins stand above it.
            assert_eq!(found.height(), 1.7);
            assert_eq!(found.leads[0].to, 4.7);
        }
    }
}
