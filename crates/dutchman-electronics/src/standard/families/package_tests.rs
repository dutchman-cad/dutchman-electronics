#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use super::*;

fn pad(x: f64, y: f64, drill: f64) -> StdPad {
    StdPad {
        x,
        y,
        w: drill + 0.6,
        h: drill + 1.0,
        through: drill > 0.0,
        drill,
    }
}
fn part<'a>(name: &str, pads: &'a [StdPad]) -> Part<'a> {
    Part {
        letters: "J".into(),
        footprint: name.to_ascii_lowercase(),
        led: false,
        pads,
        drawn: None,
    }
}
fn body(name: &str, pads: &[StdPad]) -> Standard {
    let found = find(&part(name, pads)).unwrap();
    check(&found);
    found
}

#[test]
fn xt30_contacts_follow_the_row_and_opening() {
    let pads = [pad(0., 0., 2.), pad(5., 0., 2.)];
    let name = "AMASS_XT30U-F_1x02_P5.0mm_Vertical";
    let up = body(name, &pads);
    assert_eq!(up.body[1].openings.len(), 2);
    assert_eq!(up.leads[1].openings.len(), 1);
    let flat = body("XT30PW-M_1x02_P5.0mm_Horizontal", &pads);
    assert_eq!(footprint(&flat.body).1, -12.);
    assert_eq!(flat.leads.len(), 6);
    assert!(find(&part(name, &[pads[0], pad(5.2, 0., 2.)])).is_none());
    assert!(find(&part("xt300", &pads)).is_none());
}

#[test]
fn terminal_value_must_count_each_hole() {
    let mut pads: Vec<_> = (0..5).map(|i| pad(0., 5.08 * f64::from(i), 1.2)).collect();
    let value = "Screw_Terminal_01x05";
    let generic = part("pads", &pads);
    let found = from_value(&generic, value).unwrap();
    check(&found);
    assert_eq!(found.leads.len(), 5);
    assert!(from_value(&generic, "Screw_Terminal_1x04").is_none());
    assert!(from_value(&generic, "Conn_1x05").is_none());
    pads[1].through = false;
    assert!(from_value(&part("pads", &pads), value).is_none());
}

#[test]
fn push_socket_needs_a_contact_row() {
    let mut pads: Vec<_> = (0..8).map(|i| pad(1.1 * f64::from(i), 6., 0.)).collect();
    pads.extend([-3., 11.].map(|x| StdPad {
        w: 1.5,
        ..pad(x, -6., 0.)
    }));
    let name = "Molex_104031-0811_Push-Push";
    let socket = body(name, &pads);
    assert_eq!(socket.package, "microSD card socket");
    assert_eq!(socket.body[1].openings.len(), 1);
    assert!(from_value(&part("socket", &pads), "Micro_SD_Card").is_some());
    pads[2].y = 3.;
    assert!(find(&part(name, &pads)).is_none());
}

#[test]
fn three_bent_leads_and_a_large_tab() {
    let mut pads = [
        pad(-2.54, 0., 0.),
        pad(0., 0., 0.),
        pad(2.54, 0., 0.),
        StdPad {
            w: 10.,
            h: 8.,
            ..pad(0., 8., 0.)
        },
    ];
    for name in ["D²PAK-3", "TO-263-3_TabPin2", "D2PAK"] {
        let got = body(name, &pads);
        assert_eq!(got.package, "D2PAK (TO-263)");
        let tab = footprint(&got.leads[3..]);
        assert!(tab.1 < 8. && tab.3 > 8.);
        assert_eq!(got.leads.len(), 4);
    }
    assert!(from_value(&part("generic", &pads), "D2PAK").is_some());
    pads[1].x = 0.5;
    assert!(find(&part("D2PAK", &pads)).is_none());
}

fn find(part: &Part<'_>) -> Option<Standard> {
    recognize(part, None)
}

#[test]
fn wide_dip_marks_the_numbered_corner() {
    let mut pads = [
        pad(0., 0., 0.8),
        pad(0., 2.54, 0.8),
        pad(10.16, 0., 0.8),
        pad(10.16, 2.54, 0.8),
    ];
    let name = "DIP-4_W10.16mm";
    let got = recognize(&part(name, &pads), Some(pads[2])).unwrap();
    check(&got);
    assert_eq!(got.leads.len(), 4);
    let dot = footprint(&got.extras[0].solids);
    assert!(dot.0 > 5. && dot.3 < 1.);
    assert!(find(&part("generic", &pads)).is_none());
    assert!(find(&part("DIP-40", &pads)).is_none());
    pads[2].x = 7.62;
    assert!(find(&part(name, &pads)).is_none());
}

#[test]
fn sh_mouth_faces_the_hold_downs() {
    let mut pads: Vec<_> = (0..4).map(|i| pad(f64::from(i), 0., 0.)).collect();
    pads.extend([-1.8, 4.8].map(|x| StdPad {
        w: 1.2,
        h: 1.8,
        ..pad(x, -3.875, 0.)
    }));
    let name = "JST_SH_SM04B-SRSS-TB_1x04-1MP_P1.00mm_Horizontal";
    let got = body(name, &pads);
    assert_eq!(got.leads.len(), 10);
    assert!(footprint(&got.body).1 < -4.);
    assert!(find(&part("JST_SH_SM05B-SRSS-TB", &pads)).is_none());
    assert!(find(&part("JST_SH_1x04_P1.25mm_Horizontal", &pads)).is_none());
    pads[2].x = 2.1;
    assert!(find(&part(name, &pads)).is_none());
}

#[test]
fn cell_holder_has_a_round_empty_recess() {
    let pads = [-8., 0., 8.].map(|x| StdPad {
        w: 2.,
        h: 3.,
        ..pad(x, 0., 0.)
    });
    let got = body("BatteryHolder_CR1220_SMD", &pads);
    assert_eq!(got.body[1].openings.len(), 1);
    assert!(find(&part("BatteryHolder_1x12mm", &pads)).is_some());
    assert_eq!(footprint(&got.body), (-7., -7., 7., 7.));
    assert!(find(&part("BatteryHolder_CR2032_SMD", &pads)).is_none());
    assert!(find(&part("BatteryHolder_CR1220", &pads[..2])).is_none());
}

#[test]
fn plastic_relay_has_a_pin_in_each_drill() {
    let mut pads =
        [(0., 0.), (0., 7.5), (15., 0.), (20., 7.5), (25., 0.)].map(|(x, y)| pad(x, y, 1.2));
    let name = "Relay_SPDT_Finder_40.61";
    let got = body(name, &pads);
    assert_eq!(got.leads.len(), 5);
    assert_eq!(got.height(), 25.);
    assert!(find(&part(name, &pads[..4])).is_none());
    pads[0].through = false;
    assert!(find(&part(name, &pads)).is_none());
}

#[test]
fn xt30_is_not_a_two_position_screw_terminal() {
    let pads = [0., 5.].map(|x| StdPad {
        w: 2.8,
        h: 2.8,
        ..pad(x, 0., 1.6)
    });
    let name = "XT30PW-M_Horizontal";
    assert!(super::super::recognize("J1", name, &pads).is_none());
    let mut candidate = part(name, &pads);
    candidate.drawn = Some((-3., -2., 8., 12.));
    let up = recognize(&candidate, Some(pads[1])).unwrap();
    check(&up);
    assert_eq!(footprint(&up.body).3, 12.);
    assert!(super::super::recognize("J1", "terminal", &pads).is_some());
}

/// Run the same family selection as the package writer, with the part turned
/// and on the bottom. Pad 1 is last in the file.
#[test]
fn numbered_pads_and_values_reach_the_body_in_the_part_frame() {
    use super::super::Recognizer;
    use board_model::{Board, CopperItem, Hole, PadShape, Side};
    let run = |name: &str, value: &str, pads: &[StdPad]| {
        let part = Placement {
            designator: "U1".into(),
            footprint: name.into(),
            comment: value.into(),
            side: Side::Bottom,
            at: Point { x: 10., y: 20. },
            rotation_deg: 90.,
            models: Vec::new(),
            models_hidden: false,
            footprint_library: None,
            hidden_models: Vec::new(),
            source_kind: String::new(),
            fitted: true,
            height: None,
            properties: Default::default(),
        };
        let board = Board {
            copper: pads
                .iter()
                .rev()
                .enumerate()
                .map(|(i, p)| CopperItem::Pad {
                    number: Some((pads.len() - i).to_string()),
                    net: None,
                    inner: Vec::new(),
                    bottom: None,
                    layer: 0,
                    at: Point {
                        x: 10. + p.y,
                        y: 20. + p.x,
                    },
                    shape: PadShape::Rectangle,
                    size_x: p.w,
                    size_y: p.h,
                    rotation_deg: 90.,
                    hole: p.through.then_some(Hole::Round { diameter: p.drill }),
                    plated: p.through,
                    owner: Some("U1".into()),
                    tented: [None, None],
                    mask_expansion: [None, None],
                })
                .collect(),
            ..Board::default()
        };
        let reader = Recognizer::new(&board).with_kicad(true);
        reader.recognize(&part)
    };
    let pads = [
        pad(10.16, 0., 0.8),
        pad(10.16, 2.54, 0.8),
        pad(0., 2.54, 0.8),
        pad(0., 0., 0.8),
    ];
    let opto = run("DIP-4_W10.16mm", "", &pads).unwrap();
    let dot = footprint(&opto.extras[0].solids);
    assert!(dot.0 > 5. && dot.3 < 1.);
    let row = [0., 5., 10., 15.].map(|x| pad(x, 0., 1.2));
    let screw = run("pads", "Screw_Terminal_01x04", &row).unwrap();
    assert_eq!(screw.package, "1x4 screw terminal, 5.00 mm");
    assert!(run("pads", "Conn_01x04", &row).is_none());
}
