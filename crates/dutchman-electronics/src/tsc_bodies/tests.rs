//! The generic bodies against the sizes and colors of tscircuit's own export of the same
//! footprint strings (a probe board, one part per footprint, measured with OpenCascade): every
//! color's extent along x, y and z, and where it sits above the board face, to 0.01 mm.

use super::*;

/// The extent of one group: (size, lowest z, highest z).
fn measure(g: &Group) -> Option<([f64; 3], f64, f64)> {
    let (lo, hi) = geometry::extent(&g.shapes)?;
    Some(([hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]], lo[2], hi[2]))
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 0.01
}

/// What the probe measured for one footprint: the whole part's size, then each color's size and
/// its z range above the board face (None where the probe did not give it).
type ColorProbe = (&'static str, [f64; 3], Option<(f64, f64)>);

struct Probe {
    part: &'static str,
    footprint: &'static str,
    total: [f64; 3],
    colors: &'static [ColorProbe],
}

const PROBES: &[Probe] = &[
    Probe {
        part: "R1",
        footprint: "res0402",
        total: [1.0, 0.5, 0.5],
        colors: &[
            ("#cccccc", [1.0, 0.5, 0.5], Some((0.0, 0.5))),
            ("#333333", [0.6, 0.5, 0.5], Some((0.0, 0.5))),
        ],
    },
    Probe {
        part: "R2",
        footprint: "res0603",
        total: [1.6, 0.85, 0.6],
        colors: &[
            ("#333333", [1.0, 0.85, 0.6], Some((0.0, 0.6))),
            ("#cccccc", [1.6, 0.85, 0.6], Some((0.0, 0.6))),
        ],
    },
    Probe {
        part: "R3",
        footprint: "res0805",
        total: [2.0, 1.25, 0.55],
        colors: &[
            ("#cccccc", [2.0, 1.25, 0.55], Some((0.0, 0.55))),
            ("#333333", [1.0, 1.25, 0.55], Some((0.0, 0.55))),
        ],
    },
    Probe {
        part: "R4",
        footprint: "res1206",
        total: [3.2, 1.6, 0.9],
        colors: &[
            ("#333333", [2.2, 1.6, 0.9], Some((0.0, 0.9))),
            ("#cccccc", [3.2, 1.6, 0.9], Some((0.0, 0.9))),
        ],
    },
    Probe {
        part: "C1",
        footprint: "cap0402_nonpolarized",
        total: [1.0, 0.5, 0.5],
        colors: &[
            ("#cccccc", [1.0, 0.5, 0.5], None),
            ("#856c4d", [0.6, 0.5, 0.5], None),
        ],
    },
    Probe {
        part: "C2",
        footprint: "cap0603_nonpolarized",
        total: [1.6, 0.85, 0.6],
        colors: &[
            ("#856c4d", [1.0, 0.85, 0.6], None),
            ("#cccccc", [1.6, 0.85, 0.6], None),
        ],
    },
    Probe {
        part: "C3",
        footprint: "cap0805_nonpolarized",
        total: [2.0, 1.25, 0.55],
        colors: &[
            ("#cccccc", [2.0, 1.25, 0.55], None),
            ("#856c4d", [1.0, 1.25, 0.55], None),
        ],
    },
    Probe {
        part: "C4",
        footprint: "cap1206_nonpolarized",
        total: [3.2, 1.6, 0.9],
        colors: &[
            ("#856c4d", [2.2, 1.6, 0.9], None),
            ("#cccccc", [3.2, 1.6, 0.9], None),
        ],
    },
    Probe {
        part: "D1",
        footprint: "diode0603",
        total: [1.6, 0.85, 0.6],
        colors: &[
            ("#333333", [1.0, 0.85, 0.6], None),
            ("#cccccc", [1.6, 0.85, 0.6], None),
        ],
    },
    Probe {
        part: "D2",
        footprint: "diode0805",
        total: [2.0, 1.25, 0.55],
        colors: &[
            ("#cccccc", [2.0, 1.25, 0.55], None),
            ("#333333", [1.0, 1.25, 0.55], None),
        ],
    },
    Probe {
        part: "D4",
        footprint: "sod123",
        total: [3.7, 1.55, 1.185],
        colors: &[
            ("#222222", [2.7, 1.55, 1.08], Some((0.1, 1.18))),
            ("#c4c7ca", [3.7, 0.55, 0.47], Some((0.0, 0.47))),
            ("#777777", [0.45, 1.4, 0.02], Some((1.165, 1.185))),
        ],
    },
    Probe {
        part: "U1",
        footprint: "soic8",
        total: [5.3, 4.61, 1.28],
        colors: &[
            ("#555555", [2.915, 4.61, 1.005], Some((0.275, 1.28))),
            ("#c4c7ca", [5.3, 4.41, 1.05], Some((0.0, 1.05))),
        ],
    },
    Probe {
        part: "U2",
        footprint: "sot23",
        total: [2.9, 2.9, 1.255],
        colors: &[
            ("#555555", [1.3, 2.9, 1.105], Some((0.15, 1.255))),
            ("#c4c7ca", [2.9, 2.3, 1.1], Some((0.0, 1.1))),
        ],
    },
    Probe {
        part: "U3",
        footprint: "dip8",
        total: [7.87, 10.66, 8.21],
        colors: &[
            ("#555555", [6.4, 10.66, 4.975], Some((1.0, 5.975))),
            ("#ffffff", [7.87, 9.671, 6.595], Some((-2.235, 4.36))),
        ],
    },
    Probe {
        part: "U4",
        footprint: "tssop8",
        total: [4.45, 3.0, 1.375],
        colors: &[
            ("#555555", [2.34, 3.0, 1.225], Some((0.15, 1.375))),
            ("#c4c7ca", [4.45, 1.8, 0.95], Some((0.0, 0.95))),
        ],
    },
    Probe {
        part: "U5",
        footprint: "qfn16",
        total: [4.0, 4.0, 0.8],
        colors: &[
            ("#808080", [4.0, 4.0, 0.8], Some((0.0, 0.8))),
            ("#ffffff", [4.0, 4.0, 0.05], Some((0.0, 0.05))),
        ],
    },
    Probe {
        part: "U6",
        footprint: "tqfp32",
        total: [10.5, 10.5, 1.355],
        colors: &[],
    },
    Probe {
        part: "U7",
        footprint: "sot223",
        total: [8.15, 6.5, 1.855],
        colors: &[
            ("#555555", [3.5, 6.5, 1.705], Some((0.15, 1.855))),
            ("#c4c7ca", [8.15, 5.3, 1.0], Some((0.0, 1.0))),
        ],
    },
    Probe {
        part: "U8",
        footprint: "sot23_5",
        total: [3.4, 2.9, 1.355],
        colors: &[
            ("#555555", [1.6, 2.9, 1.205], Some((0.15, 1.355))),
            ("#c4c7ca", [3.4, 2.4, 1.1], Some((0.0, 1.1))),
        ],
    },
    Probe {
        part: "J1",
        footprint: "pinrow4",
        total: [10.16, 2.54, 10.5],
        colors: &[
            ("#222222", [10.16, 2.54, 2.0], Some((0.0, 2.0))),
            ("#c0c0c0", [8.25, 0.63, 10.5], Some((-2.5, 8.0))),
        ],
    },
    Probe {
        part: "J2",
        footprint: "pinrow6_p2.54",
        total: [15.24, 2.54, 10.5],
        colors: &[
            ("#222222", [15.24, 2.54, 2.0], Some((0.0, 2.0))),
            ("#c0c0c0", [13.33, 0.63, 10.5], Some((-2.5, 8.0))),
        ],
    },
    Probe {
        part: "J3",
        footprint: "pinrow2_female",
        total: [5.08, 2.54, 8.0],
        colors: &[
            ("#1a1a1a", [5.08, 2.54, 5.0], Some((0.0, 5.0))),
            ("#ffffff", [3.548, 1.008, 3.504], Some((-3.0, 0.504))),
        ],
    },
];

#[test]
fn bodies_match_the_sizes_and_colors_tscircuit_measured() {
    for probe in PROBES {
        let kind = "";
        let Some(body) = body_for(probe.footprint, kind) else {
            panic!("{} {}: no body", probe.part, probe.footprint);
        };
        let (lo, hi) = extent(&body.groups).unwrap_or_default();
        for (k, want) in probe.total.iter().enumerate() {
            let got =
                hi.get(k).copied().unwrap_or_default() - lo.get(k).copied().unwrap_or_default();
            assert!(
                close(got, *want),
                "{} {}: whole part axis {k} is {got}, tscircuit's is {want}",
                probe.part,
                probe.footprint
            );
        }
        for (color, size, z) in probe.colors {
            // All groups of this color together.
            let shapes: Vec<Shape> = body
                .groups
                .iter()
                .filter(|g| g.color == *color)
                .flat_map(|g| g.shapes.iter().cloned())
                .collect();
            assert!(
                !shapes.is_empty(),
                "{} {}: no group of color {color}",
                probe.part,
                probe.footprint
            );
            let merged = Group {
                label: "",
                shapes,
                color: (*color).into(),
                roughness: 0.0,
            };
            let (got, z0, z1) = measure(&merged).unwrap_or_default();
            for (k, want) in size.iter().enumerate() {
                assert!(
                    close(got.get(k).copied().unwrap_or_default(), *want),
                    "{} {} {color}: axis {k} is {:?}, tscircuit's is {size:?}",
                    probe.part,
                    probe.footprint,
                    got
                );
            }
            if let Some((a, b)) = z {
                assert!(
                    close(z0, *a) && close(z1, *b),
                    "{} {} {color}: z {z0}..{z1}, tscircuit's {a}..{b}",
                    probe.part,
                    probe.footprint
                );
            }
        }
    }
}

/// Every footprint string with a body writes every group as a closed STEP solid.
#[test]
fn every_supported_body_writes_to_step() -> Result<(), Box<dyn std::error::Error>> {
    let strings = [
        "0201",
        "01005",
        "1210",
        "2010",
        "2512",
        "res0402",
        "cap1206",
        "diode0603",
        "led0402",
        "led0603",
        "led0805",
        "led0603_color(red)",
        "soic8",
        "soic14",
        "soic16_w7.5mm",
        "soic8_p1.27mm",
        "tssop14",
        "tssop20",
        "msop8",
        "msop10",
        "sot23",
        "sot23_3",
        "sot23_5",
        "sot223",
        "sod123",
        "sod123f",
        "sod123fl",
        "sod123w",
        "dip8",
        "dip14",
        "dip16_w10mm",
        "qfn16",
        "qfn20",
        "qfn32",
        "qfn48",
        "qfp32",
        "qfp44",
        "qfp64",
        "qfp100",
        "qfp208",
        "tqfp32",
        "tqfp64",
        "lqfp32",
        "lqfp48",
        "lqfp100",
        "pinrow1",
        "pinrow4",
        "pinrow2_rows2",
        "pinrow6_invert",
        "pinrow3_smd",
        "pinrow3_rightangle",
        "pinheader4",
        "pinrow4_female",
        "pinrow5_female_rows2",
    ];
    for s in strings {
        let body = body_for(s, "").ok_or_else(|| format!("{s}: no body"))?;
        assert!(!body.groups.is_empty(), "{s}");
        for g in &body.groups {
            board_step::shapes(&g.shapes, "part", "test")
                .map_err(|e| format!("{s} {}: {e}", g.label))?;
        }
    }
    Ok(())
}

#[test]
fn footprint_strings_are_parsed_for_their_options() {
    let f = Footprint::parse("pinrow6_p2.54mm_rows2_female").unwrap_or_default();
    assert_eq!((f.name, f.count.as_str()), ("pinrow", "6"));
    assert_eq!(f.number("p"), Some(2.54));
    assert_eq!(f.number("rows"), Some(2.0));
    assert!(f.flags.contains("female"));
    let f = Footprint::parse("soic8_w0.3in_pl40mil").unwrap_or_default();
    assert!((f.number("w").unwrap_or_default() - 7.62).abs() < 1e-9);
    assert!((f.number("pl").unwrap_or_default() - 1.016).abs() < 1e-9);
    let f = Footprint::parse("sot23_5").unwrap_or_default();
    assert_eq!((f.name, f.pins), ("sot23", Some(5)));
    let f = Footprint::parse("diode0603_anodepin2_cathodepin1_color(red)").unwrap_or_default();
    assert_eq!((f.name, f.count.as_str()), ("diode", "0603"));
    assert_eq!(f.color.as_deref(), Some("red"));
    assert!(f.unknown.is_empty());
    let f = Footprint::parse("0402").unwrap_or_default();
    assert_eq!((f.name, f.count.as_str()), ("", "0402"));
    let f = Footprint::parse("sod123fl").unwrap_or_default();
    assert_eq!(f.name, "sod123fl");
    assert!(Footprint::parse("bga64").is_none());
    assert!(Footprint::parse("soicx").is_none());
    assert!(Footprint::parse("").is_none());
}

#[test]
fn colors_come_from_the_footprint_string_or_the_kind_of_part() {
    let color = |s: &str, kind: &str, label: &str| -> String {
        body_for(s, kind)
            .and_then(|b| b.groups.into_iter().find(|g| g.label == label))
            .map(|g| g.color)
            .unwrap_or_default()
    };
    assert_eq!(color("diode0603_color(red)", "simple_diode", ""), "#ff0000");
    assert_eq!(color("res0603_color(#00ff00)", "", ""), "#00ff00");
    assert_eq!(color("led0603", "simple_led", "lens"), "#ffe8a0");
    assert_eq!(
        color("led0603_color(blue)", "simple_led", "lens"),
        "#0000ff"
    );
    // A bare size of a capacitor is brown; of anything else a resistor's dark body.
    assert_eq!(color("0603", "simple_capacitor", ""), "#856c4d");
    assert_eq!(color("0603", "simple_resistor", ""), "#333333");
    // A capacitor named `cap` is always brown, whatever color it asks for.
    assert_eq!(
        color("cap0603_color(red)", "simple_capacitor", ""),
        "#856c4d"
    );
    assert_eq!(css_color("#abc").as_deref(), Some("#aabbcc"));
    assert_eq!(css_color("Grey").as_deref(), Some("#808080"));
    assert_eq!(css_color("#12345"), None);
    assert_eq!(css_color("not-a-color"), None);
}

#[test]
fn what_is_not_ported_or_not_understood_is_said_or_left_to_the_pads() -> Result<(), String> {
    // No body of ours for these: the pads decide.
    for s in [
        "bga64", "to220_3", "soic", "qfn7", "sot23_4", "dip7", "0001",
    ] {
        assert!(body_for(s, "").is_none(), "{s}");
    }
    let body = body_for("soic8_zz3", "").ok_or("soic8_zz3")?;
    assert!(body.notes.iter().any(|n| n.contains("zz3")));
    let body = body_for("res0603_color(notacolor)", "").ok_or("res")?;
    assert!(body.notes.iter().any(|n| n.contains("notacolor")));
    let body = body_for("tqfp32", "").ok_or("tqfp")?;
    assert!(body.notes.iter().any(|n| n.contains("64-lead")));
    let body = body_for("pinrow2_female", "").ok_or("female")?;
    assert!(body.notes.iter().any(|n| n.contains("flared")));
    Ok(())
}

#[test]
fn a_hull_of_a_box_is_the_box_and_a_cut_corner_is_one_plane() {
    let corners = geometry::box_corners([0.0; 3], [2.0, 2.0, 2.0]);
    let solid = geometry::hull(&corners).unwrap_or_else(|| Polyhedron {
        faces: Vec::new(),
        pits: Vec::new(),
    });
    assert_eq!(solid.faces.len(), 6);
    assert!(solid.faces.iter().all(|f| f.len() == 4));
    let k = std::f64::consts::FRAC_1_SQRT_2;
    let cut = geometry::cut(&solid, &[([k, k, 0.0], 1.0 * k)]).unwrap_or_else(|| Polyhedron {
        faces: Vec::new(),
        pits: Vec::new(),
    });
    // The corner at (1, 1) is cut off by x + y <= 1.
    assert_eq!(cut.faces.len(), 7);
    assert!(cut
        .faces
        .iter()
        .flatten()
        .all(|c| c[0] + c[1] <= 1.0 + 1e-9));
}

fn volume(faces: &[Vec<V3>]) -> f64 {
    let mut volume = 0.0;
    for face in faces {
        for pair in face[1..].windows(2) {
            let (a, b, c) = (face[0], pair[0], pair[1]);
            volume += (a[0] * (b[1] * c[2] - b[2] * c[1])
                + a[1] * (b[2] * c[0] - b[0] * c[2])
                + a[2] * (b[0] * c[1] - b[1] * c[0]))
                / 6.0;
        }
    }
    volume
}

fn surface_distance(p: V3, faces: &[Vec<V3>]) -> f64 {
    let sub = |a: V3, b: V3| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let dot = |a: V3, b: V3| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
    let cross = |a: V3, b: V3| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    faces
        .iter()
        .map(|f| {
            let mut n = [0.0; 3];
            for (a, b) in f.iter().zip(f.iter().cycle().skip(1)) {
                let c = cross(*a, *b);
                for (v, delta) in n.iter_mut().zip(c) {
                    *v += delta;
                }
            }
            let len = dot(n, n).sqrt();
            if len < 1e-12 {
                return f64::INFINITY;
            }
            let n = n.map(|v| v / len);
            let h = dot(sub(p, f[0]), n);
            let q = [p[0] - h * n[0], p[1] - h * n[1], p[2] - h * n[2]];
            let mut inside = true;
            let mut edge_distance = f64::INFINITY;
            for (a, b) in f.iter().zip(f.iter().cycle().skip(1)) {
                let edge = sub(*b, *a);
                inside &= dot(cross(edge, sub(q, *a)), n) >= -1e-9;
                let t = (dot(sub(p, *a), edge) / dot(edge, edge)).clamp(0.0, 1.0);
                let near = [a[0] + t * edge[0], a[1] + t * edge[1], a[2] + t * edge[2]];
                edge_distance = edge_distance.min(dot(sub(p, near), sub(p, near)).sqrt());
            }
            if inside {
                h.abs()
            } else {
                edge_distance
            }
        })
        .fold(f64::INFINITY, f64::min)
}

#[test]
fn native_pits_match_volume_and_surface_without_moving() {
    // Independent native source output; dimensions and derivation are beside the fixture.
    let native: serde_json::Value =
        serde_json::from_str(include_str!("../../tests/fixtures/tsc-pits/native.json")).unwrap();
    for case in native.as_array().unwrap() {
        let footprint = case["footprint"].as_str().unwrap();
        let expected: Vec<Vec<V3>> = serde_json::from_value(case["faces"].clone()).unwrap();
        let body = body_for(footprint, "").unwrap();
        assert!(body.notes.is_empty(), "{footprint}: {:?}", body.notes);
        let Shape::Polyhedron(actual) = &body.groups[0].shapes[0] else {
            panic!("body");
        };
        assert!(actual.pits.is_empty());
        assert!(
            (volume(&actual.faces) - volume(&expected)).abs() < 0.0001,
            "{footprint}: {} vs {}",
            volume(&actual.faces),
            volume(&expected)
        );
        // Bidirectional surface samples include all corners and a barycentric grid on
        // every face. Both surfaces use exactly the native 32 cutter planes.
        for (from, to) in [(&actual.faces, &expected), (&expected, &actual.faces)] {
            for face in from {
                for pair in face[1..].windows(2) {
                    for i in 0..=8 {
                        for k in 0..=8 - i {
                            let (u, v) = (f64::from(i) / 8.0, f64::from(k) / 8.0);
                            let mut p = [0.0; 3];
                            for (axis, coordinate) in p.iter_mut().enumerate() {
                                *coordinate = face[0][axis] * (1.0 - u - v)
                                    + pair[0][axis] * u
                                    + pair[1][axis] * v;
                            }
                            let d = surface_distance(p, to);
                            assert!(d < 0.001, "{footprint}: surface distance {d} at {p:?}");
                        }
                    }
                }
            }
        }
        // The writer verifies opposite uses of every shared edge: a closed STEP BREP.
        board_step::shapes(&body.groups[0].shapes, footprint, "native pit").unwrap();
    }
}

#[test]
fn pit_rejects_nonfinite_dimensions() {
    let mut b = geometry::hull(&geometry::box_corners([0.0; 3], [2.0; 3])).unwrap();
    assert!(geometry::pit(&mut b, [f64::NAN, 0.0, 1.0], 0.2).is_none());
    assert!(geometry::pit(&mut b, [0.0, 0.0, 1.0], f64::INFINITY).is_none());
}

#[test]
fn soic_lead_keeps_the_normal_width_of_its_bent_strip() {
    // Native jscad-electronics 0.0.243 SmdChipLead volume, measured locally:
    // 0.26486978732874683 mm³, with these SOIC defaults.
    let profile = geometry::lead_profile(&Lead {
        width: 0.6,
        thickness: 0.25,
        contact: 0.5,
        distance: 1.3,
        height: 0.8,
        curve: None,
    });
    let area = profile
        .iter()
        .zip(profile.iter().cycle().skip(1))
        .take(profile.len())
        .map(|(a, b)| a.0 * b.1 - b.0 * a.1)
        .sum::<f64>()
        .abs()
        / 2.0;
    assert!(
        (area * 0.6 - 0.26486978732874683).abs() < 0.000001,
        "{area}"
    );
}
