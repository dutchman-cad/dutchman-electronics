//! Original inline test boards made for Dutchman Electronics. Released under CC0 1.0
//! (public domain): https://creativecommons.org/publicdomain/zero/1.0/
//! Known numbers are the measured table in docs/kicad-stackup.md.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use board_model::{InputFormat, Severity};

fn board(t: f64, n: usize, entries: Option<&[(&str, f64)]>) -> board_model::ReadOutcome {
    let mut layers =
        String::from("(0 F.Cu signal) (2 B.Cu signal) (1 F.Mask user) (3 B.Mask user)");
    for i in 1..n - 1 {
        layers += &format!("({} In{i}.Cu signal)", i + 3);
    }
    let setup = entries
        .map(|entries| {
            let mut s = String::from("(setup (stackup");
            for (name, t) in entries {
                s += &format!("(layer \"{name}\" (thickness {t}))");
            }
            s + "))"
        })
        .unwrap_or_default();
    kicad_pcb::KiCad.read(format!("(kicad_pcb (version 20241229) (general (thickness {t})) (layers {layers}) {setup})").as_bytes()).unwrap()
}
fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 0.001, "{a} != {b}");
}
fn check(o: &board_model::ReadOutcome, d: f64, cu: [f64; 2], inner: &[(f64, f64)]) {
    let s = o.board.stack.as_ref().unwrap();
    near(s.body_top, d);
    near(s.copper[0], cu[0]);
    near(s.copper[1], cu[1]);
    near(s.part_plane[0], d + cu[0] + 0.05);
    near(s.part_plane[1], -(cu[1] + 0.05));
    let mut bands = Vec::new();
    for l in o.board.layers.iter().filter(|l| l.name.ends_with(".Cu")) {
        let p = l.position.unwrap();
        let z = d - p.depth - p.thickness;
        match l.name.as_str() {
            "F.Cu" => near(z, d),
            "B.Cu" => near(z, -cu[1]),
            _ => bands.push((z, z + p.thickness)),
        }
    }
    bands.reverse();
    assert_eq!(bands.len(), inner.len());
    for ((a, b), (c, d)) in bands.iter().zip(inner) {
        near(*a, *c);
        near(*b, *d);
    }
}
#[test]
fn default_core_counts_only_the_mask_layers_present() {
    // KiCad 10.0.8 STEP exports of one CC0 board at thickness 1.6: core top
    // 1.53 with no mask layer, 1.52 with F.Mask only, 1.51 with both.
    for (masks, d) in [
        ("", 1.53),
        ("(1 F.Mask user)", 1.52),
        ("(1 F.Mask user) (3 B.Mask user)", 1.51),
    ] {
        let o = kicad_pcb::KiCad
            .read(format!("(kicad_pcb (version 20241229) (general (thickness 1.6)) (layers (0 F.Cu signal) (2 B.Cu signal) {masks}))").as_bytes())
            .unwrap();
        near(o.board.stack.as_ref().unwrap().body_top, d);
    }
    // Without a layer table KiCad uses its default layers, both masks included.
    let o = kicad_pcb::KiCad
        .read(b"(kicad_pcb (version 20241229) (general (thickness 1.6)))")
        .unwrap();
    near(o.board.stack.as_ref().unwrap().body_top, 1.51);
}
#[test]
fn every_default_thickness_row() {
    for (t, d) in [
        (0.4, 0.31),
        (0.6, 0.51),
        (0.8, 0.71),
        (1.0, 0.91),
        (1.2, 1.11),
        (1.6, 1.51),
        (2.0, 1.91),
        (2.4, 2.31),
        (3.2, 3.11),
    ] {
        let o = board(t, 2, None);
        check(&o, d, [0.035; 2], &[]);
        assert!(o
            .notes
            .iter()
            .any(|n| n.severity == Severity::Info && n.message.contains("assumed")));
    }
    check(
        &board(1.6, 4, None),
        1.51,
        [0.035; 2],
        &[(0.48, 0.515), (0.995, 1.03)],
    );
    check(
        &board(1.6, 6, None),
        1.51,
        [0.035; 2],
        &[
            (0.274, 0.309),
            (0.583, 0.618),
            (0.892, 0.927),
            (1.201, 1.236),
        ],
    );
}
#[test]
fn every_explicit_stack_row_and_mismatch_both_directions() {
    let four = [
        ("F.Mask", 0.01),
        ("F.Cu", 0.035),
        ("dielectric 1", 0.15),
        ("In1.Cu", 0.035),
        ("dielectric 2", 1.0),
        ("In2.Cu", 0.0175),
        ("dielectric 3", 0.25),
        ("B.Cu", 0.035),
        ("B.Mask", 0.01),
    ];
    check(
        &board(1.5425, 4, Some(&four)),
        1.4525,
        [0.035; 2],
        &[(0.25, 0.2675), (1.2675, 1.3025)],
    );
    let six = [
        ("F.Mask", 0.01),
        ("F.Cu", 0.035),
        ("dielectric 1", 0.1),
        ("In1.Cu", 0.0175),
        ("dielectric 2", 0.3),
        ("In2.Cu", 0.035),
        ("dielectric 3", 0.15),
        ("In3.Cu", 0.035),
        ("dielectric 4", 0.5),
        ("In4.Cu", 0.0175),
        ("dielectric 5", 0.12),
        ("B.Cu", 0.035),
        ("B.Mask", 0.01),
    ];
    check(
        &board(1.365, 6, Some(&six)),
        1.275,
        [0.035; 2],
        &[
            (0.12, 0.1375),
            (0.6375, 0.6725),
            (0.8225, 0.8575),
            (1.1575, 1.175),
        ],
    );
    for (general, d, cu, warn) in [
        (1.625, 1.5, 0.07, false),
        (1.6, 1.11, 0.035, true),
        (2.0, 1.51, 0.035, true),
        (1.2, 1.51, 0.035, true),
    ] {
        let e = [
            ("F.Mask", 0.01),
            ("F.Cu", cu),
            ("dielectric 1", d),
            ("B.Cu", 0.035),
            ("B.Mask", 0.01),
        ];
        let o = board(general, 2, Some(&e));
        check(&o, d, [cu, 0.035], &[]);
        assert_eq!(
            o.notes.iter().any(|n| n.severity == Severity::Warning
                && n.message.contains("using")
                && n.message.contains("as KiCad does")),
            warn
        );
    }
}

#[test]
fn mask_thickness_does_not_change_the_measured_part_gap() {
    let entries = [
        ("F.Mask", 0.02),
        ("F.Cu", 0.07),
        ("dielectric 1", 1.4),
        ("B.Cu", 0.07),
        ("B.Mask", 0.02),
    ];
    let o = board(1.6, 2, Some(&entries));
    check(&o, 1.4, [0.07; 2], &[]);
    assert_eq!(o.board.stack.as_ref().unwrap().mask, [0.02; 2]);
}

#[test]
fn malformed_stack_thickness_is_reported_and_never_panics() {
    let o = kicad_pcb::KiCad.read(b"(kicad_pcb (version 20241229) (general (thickness 1.6)) (layers (0 F.Cu signal) (2 B.Cu signal)) (setup (stackup (layer F.Cu (thickness -1)) (layer B.Cu (thickness 1e300)) (layer \"dielectric 1\" (thickness nope)))))").unwrap();
    assert!(o.notes.iter().any(|n| n.severity == Severity::Warning));
    assert!(o.board.stack.as_ref().unwrap().body_top.is_finite());
}

#[test]
fn a_stack_up_without_dielectric_thickness_uses_the_board_thickness() {
    let o = kicad_pcb::KiCad
        .read(
            br#"(kicad_pcb (version 20241229) (general (thickness 1.6))
      (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
      (setup (stackup (layer "F.Mask" (color "Red")) (layer "B.Mask" (color "Red"))))
      (gr_rect (start 0 0) (end 10 5) (stroke (width 0.1) (type default)) (fill no) (layer "Edge.Cuts")))"#,
        )
        .unwrap();
    // No stack-up rule: core = 1.6 - 0.09 mm.
    near(o.board.stack.as_ref().unwrap().body_top, 1.51);
    assert!(o
        .notes
        .iter()
        .any(|n| n.message.contains("no dielectric thickness")));
}
