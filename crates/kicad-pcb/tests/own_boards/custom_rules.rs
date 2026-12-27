//! `k10-custom-rules`: a custom rules file, and copper on either side of its three rules. The
//! rules themselves are not read into the board, so the test takes them from the file.
use super::*;
use kicad_pcb::sexpr::{parse, Node};

const BOARD: &[u8] = include_bytes!("../boards/k10-custom-rules.kicad_pcb");
const RULES: &str = include_str!("../boards/k10-custom-rules.kicad_dru");

/// The least value the file states for a constraint, in millimeters.
fn least(rules: &Node, constraint: &str) -> f64 {
    let found = rules
        .children("rule")
        .filter_map(|r| r.child("constraint"))
        .find(|c| c.str_at(0) == Some(constraint))
        .unwrap();
    let value = found.child("min").unwrap().str_at(0).unwrap();
    value.strip_suffix("mm").unwrap().parse().unwrap()
}

#[test]
fn the_rules_file_is_known_to_hold_rules() {
    assert!(kicad_pcb::has_custom_rules(RULES.as_bytes()));
    assert!(!kicad_pcb::has_custom_rules(b"(version 1)\n"));
}

#[test]
fn the_copper_is_on_either_side_of_each_rule_as_kicad_reports() {
    let rules = parse(&format!("(rules {RULES})")).unwrap();
    let out = design(BOARD);

    let vias: Vec<_> = out
        .board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Via {
                at,
                diameter,
                drill,
                layers: None,
                ..
            } => Some((*at, *diameter, *drill)),
            _ => None,
        })
        .collect();
    assert_eq!(vias.len(), 6);
    let via = |x: f64, y: f64| {
        *vias
            .iter()
            .find(|v| same(v.0, p(x, y)))
            .unwrap_or_else(|| panic!("no via at ({x}, {y})"))
    };
    let between = |a: (Point, f64, f64), b: (Point, f64, f64)| {
        (a.0.x - b.0.x).hypot(a.0.y - b.0.y) - (a.2 + b.2) / 2.0
    };
    let hole_to_hole = least(&rules, "hole_to_hole");
    assert!(near(hole_to_hole, 0.3));
    let close = between(via(6.0, 6.0), via(6.65, 6.0));
    let apart = between(via(14.0, 6.0), via(14.75, 6.0));
    assert!(near(close, 0.25) && close < hole_to_hole);
    assert!(near(apart, 0.35) && apart > hole_to_hole);

    let ring = |v: (Point, f64, f64)| (v.1 - v.2) / 2.0;
    let annular_width = least(&rules, "annular_width");
    assert!(near(annular_width, 0.15));
    let (thin, wide) = (ring(via(6.0, 12.0)), ring(via(14.0, 12.0)));
    assert!(near(thin, 0.1) && thin < annular_width);
    assert!(near(wide, 0.18) && wide > annular_width);

    let edge_clearance = least(&rules, "edge_clearance");
    assert!(near(edge_clearance, 0.5));
    let right = corners(&out.board.outline.outer)
        .iter()
        .map(|c| c.x)
        .fold(f64::MIN, f64::max);
    assert!(near(right, p(30.0, 0.0).x));
    let to_edge = |x: f64, y: f64| {
        out.board
            .copper
            .iter()
            .find_map(|c| match c {
                CopperItem::Track {
                    from, to, width, ..
                } if same(*from, p(x, y)) && same(*to, p(x, y + 4.0)) => {
                    Some(right - from.x - width / 2.0)
                }
                _ => None,
            })
            .unwrap()
    };
    let (near_edge, inside) = (to_edge(29.5, 4.0), to_edge(29.3, 12.0));
    assert!(near(near_edge, 0.4) && near_edge < edge_clearance);
    assert!(near(inside, 0.6) && inside > edge_clearance);
}
