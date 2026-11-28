//! Cylinder bodies tilted about X or Y, turned, on the bottom side and at 45 degrees, and an LED
//! lying on its side, checked against the boxes in tests/boards/README.txt ("Tilted cylinder
//! bodies") to 0.001 mm. Each body is placed as the board model says: its outline extruded from
//! `standoff` to `height`, turned about X, then Y, then Z, moved by its offset, and then put in
//! the part's frame (see `board_model::Placement`).

// 3 x 3 matrices and boxes of six, indexed by fixed numbers below their size.
#![allow(clippy::indexing_slicing)]

use altium_pcbdoc::Altium;
use board_model::{InputFormat, ModelRef, ModelSource, Placement, ReadOutcome, Segment, Side};

const TOLERANCE: f64 = 0.001;

type Matrix = [[f64; 3]; 3];

fn read(name: &str) -> Result<ReadOutcome, Box<dyn std::error::Error>> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards")
        .join(name);
    Ok(Altium.read(&std::fs::read(path)?)?)
}

fn turn(axis: usize, deg: f64) -> Matrix {
    let (s, c) = deg.to_radians().sin_cos();
    match axis {
        0 => [[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]],
        1 => [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]],
        _ => [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]],
    }
}

fn times(a: &Matrix, b: &Matrix) -> Matrix {
    let mut m = [[0.0; 3]; 3];
    for (i, row) in m.iter_mut().enumerate() {
        for (j, cell) in row.iter_mut().enumerate() {
            *cell = (0..3).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    m
}

fn apply(m: &Matrix, p: [f64; 3]) -> [f64; 3] {
    [0, 1, 2].map(|i| m[i][0] * p[0] + m[i][1] * p[1] + m[i][2] * p[2])
}

/// A body point in board coordinates, z from the face the part sits on (up from the top face,
/// down from the bottom face as negative).
fn on_board(part: &Placement, model: &ModelRef, p: [f64; 3]) -> [f64; 3] {
    let [rx, ry, rz] = model.rotation_deg;
    let body = times(&turn(2, rz), &times(&turn(1, ry), &turn(0, rx)));
    let q = apply(&body, p);
    let q = [0, 1, 2].map(|i| q[i] + model.offset[i]);
    let mut frame = turn(2, part.rotation_deg);
    if part.side == Side::Bottom {
        frame = times(&frame, &turn(0, 180.0));
    }
    let w = apply(&frame, q);
    [w[0] + part.at.x, w[1] + part.at.y, w[2]]
}

/// The box (x, y, z lows, then highs) of one body: a cylinder (a whole circle extruded) or a
/// sphere.
fn body_box(part: &Placement, model: &ModelRef) -> Result<[f64; 6], String> {
    match &model.source {
        ModelSource::Extruded {
            outline,
            standoff,
            height,
        } => {
            let [Segment::Arc { center, radius, .. }] = outline.segments.as_slice() else {
                return Err(format!("not a cylinder: {outline:?}"));
            };
            let base = on_board(part, model, [center.x, center.y, *standoff]);
            let top = on_board(part, model, [center.x, center.y, *height]);
            let length = (0..3)
                .map(|i| (top[i] - base[i]).powi(2))
                .sum::<f64>()
                .sqrt();
            let mut b = [0.0; 6];
            for i in 0..3 {
                // A disc's reach along axis i is its radius times the sine of the angle between
                // the cylinder's axis and that axis.
                let along = (top[i] - base[i]) / length;
                let reach = radius * (1.0 - along * along).max(0.0).sqrt();
                b[i] = base[i].min(top[i]) - reach;
                b[i + 3] = base[i].max(top[i]) + reach;
            }
            Ok(b)
        }
        ModelSource::Sphere { center, z, radius } => {
            let c = on_board(part, model, [center.x, center.y, *z]);
            Ok([
                c[0] - radius,
                c[1] - radius,
                c[2] - radius,
                c[0] + radius,
                c[1] + radius,
                c[2] + radius,
            ])
        }
        other => Err(format!("not a cylinder or sphere: {other:?}")),
    }
}

/// R1's bodies' boxes on a board, in the order the part holds them; no body is left out.
fn boxes(name: &str) -> Result<Vec<[f64; 6]>, Box<dyn std::error::Error>> {
    let out = read(name)?;
    let [r1] = out.board.components.as_slice() else {
        return Err(format!("{name}: expected one part").into());
    };
    let dropped: Vec<_> = out
        .notes
        .iter()
        .filter(|n| n.message.contains("3D bod"))
        .collect();
    assert!(dropped.is_empty(), "{name}: {dropped:?}");
    Ok(r1
        .models
        .iter()
        .map(|m| body_box(r1, m))
        .collect::<Result<_, _>>()?)
}

fn near(got: &[f64; 6], want: [f64; 6]) -> bool {
    got.iter()
        .zip(want)
        .all(|(g, w)| (g - w).abs() <= TOLERANCE)
}

/// Each board's one tilted cylinder: x, y and z lows, then highs, as Altium gives them.
#[test]
fn tilted_cylinders_lie_where_altium_puts_them() -> Result<(), Box<dyn std::error::Error>> {
    let cases = [
        // ROTX 90: along -y.
        (
            "body-cylinder-rotx.PcbDoc",
            [24.5, 13.0, 0.0, 25.5, 15.0, 1.0],
        ),
        // ROTY 90: along +x.
        (
            "body-cylinder-roty.PcbDoc",
            [25.0, 14.5, 0.0, 27.0, 15.5, 1.0],
        ),
        // ROTX 90, ROTZ 30: turned counter-clockwise from -y.
        (
            "body-cylinder-tilt-turn.PcbDoc",
            [24.567, 13.018, 0.0, 26.433, 15.25, 1.0],
        ),
        // The same on a bottom-side part at 180: mirrored in y about 15, 0 to 1 below the face.
        (
            "body-cylinder-bottom-tilt-turn.PcbDoc",
            [24.567, 14.75, -1.0, 26.433, 16.982, 0.0],
        ),
        // ROTX 45, no standoff: the base disc's lower edge 0.354 into the board.
        (
            "body-cylinder-tilt-45.PcbDoc",
            [24.5, 13.232, -0.354, 25.5, 15.354, 1.768],
        ),
    ];
    for (name, want) in cases {
        let got = boxes(name)?;
        let [one] = got.as_slice() else {
            return Err(format!("{name}: {got:?}").into());
        };
        assert!(near(one, want), "{name}: {one:?}, want {want:?}");
    }
    Ok(())
}

/// body-led-lying: the lens lies along -y like body-cylinder-rotx, the dome is a sphere of 0.5
/// at (25, 13) whose center is 0.5 (its DZ) above the board, and the two legs stand upright at
/// (24.7, 15.3) and (25.3, 15.3).
#[test]
fn a_lying_led_has_its_lens_dome_and_legs() -> Result<(), Box<dyn std::error::Error>> {
    let mut got = boxes("body-led-lying.PcbDoc")?;
    got.sort_by(|a, b| {
        (a[1], a[0])
            .partial_cmp(&(b[1], b[0]))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let want = [
        [24.5, 12.5, 0.0, 25.5, 13.5, 1.0],
        [24.5, 13.0, 0.0, 25.5, 15.0, 1.0],
        [24.55, 15.15, 0.0, 24.85, 15.45, 1.0],
        [25.15, 15.15, 0.0, 25.45, 15.45, 1.0],
    ];
    assert_eq!(got.len(), want.len(), "{got:?}");
    for (g, w) in got.iter().zip(want) {
        assert!(near(g, w), "{g:?}, want {w:?}");
    }
    Ok(())
}
