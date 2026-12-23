//! The Gerber layer reader against the Layer Format Specification (2026.05), one small
//! hand-written file per feature. Every file below was written for this test from the
//! specification's rules (no exported or third-party file is used); each test works its numbers
//! out in a comment and checks the geometry the reader draws to 0.001 mm (areas to 0.001 mm²,
//! 0.01 mm² where the reader has to flatten curves to combine them).
//!
//! The reader takes a set of files, so each file goes in as the entry of a set of its own (some
//! tests add a profile or a second layer). Copper comes back as `CopperItem::Region`s, legend as
//! `Graphic::Area`s and mask openings as `MaskOpening`s; their contours keep exact arcs wherever
//! the reader did not have to combine objects.

#![allow(clippy::panic, clippy::indexing_slicing)]

use std::f64::consts::PI;

use board_model::{Contour, CopperItem, Graphic, LayerKind, ReadOutcome, Segment, Severity, Side};
use gerber::{read_set, SetFile};

// ---------------------------------------------------------------------------------------------
// Files and sets
// ---------------------------------------------------------------------------------------------

/// Millimeters, two integer and four decimal digits: `10000` is 1 mm.
const MM: &str = "%FSLAX24Y24*%\n%MOMM*%\n";

/// A layer file with its `.FileFunction`, the head (FS and MO) and the commands.
fn layer_file(function: &str, head: &str, body: &str) -> String {
    format!("%TF.FileFunction,{function}*%\n{head}{body}M02*\n")
}

/// Reads a set whose entry is the first file.
fn read_files(files: &[(&str, String)]) -> ReadOutcome {
    let set: Vec<SetFile> = files
        .iter()
        .map(|(name, text)| SetFile {
            name: (*name).to_string(),
            bytes: text.clone().into_bytes(),
        })
        .collect();
    read_set(files[0].0, &set).unwrap_or_else(|e| panic!("{e}"))
}

/// A filled area: the outer contour and its holes.
type Shape = (Contour, Vec<Contour>);

fn regions(out: &ReadOutcome) -> Vec<Shape> {
    out.board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Region { contour, holes, .. } => Some((contour.clone(), holes.clone())),
            _ => None,
        })
        .collect()
}

/// The copper of a one-layer set (L1, top) with the given head and commands.
fn copper_with(head: &str, body: &str) -> Vec<Shape> {
    let out = read_files(&[("top.gbr", layer_file("Copper,L1,Top", head, body))]);
    regions(&out)
}

/// The copper of a millimeter file.
fn copper(body: &str) -> Vec<Shape> {
    copper_with(MM, body)
}

/// What one flash of an aperture (given by its definitions, selected as D10) draws.
fn flashed(definitions: &str, at: &str) -> Vec<Shape> {
    copper(&format!("{definitions}D10*\n{at}D03*\n"))
}

/// What `commands` draw with a 0.5 mm round aperture (D10).
fn drawn(commands: &str) -> Vec<Shape> {
    copper(&format!("%ADD10C,0.5*%\nD10*\n{commands}"))
}

// ---------------------------------------------------------------------------------------------
// Measuring
// ---------------------------------------------------------------------------------------------

/// The area inside a contour, arcs included exactly (Green's theorem), whichever way it runs.
fn contour_area(c: &Contour) -> f64 {
    let mut twice = 0.0;
    for s in &c.segments {
        twice += match *s {
            Segment::Line { from, to } => from.x * to.y - to.x * from.y,
            Segment::Arc {
                center,
                radius,
                start_deg,
                ..
            } => {
                let sweep = s.sweep_deg().unwrap_or(0.0).to_radians();
                let a = start_deg.to_radians();
                let e = a + sweep;
                radius * radius * sweep + radius * center.x * (e.sin() - a.sin())
                    - radius * center.y * (e.cos() - a.cos())
            }
        };
    }
    (twice / 2.0).abs()
}

fn shape_area((outer, holes): &Shape) -> f64 {
    contour_area(outer) - holes.iter().map(contour_area).sum::<f64>()
}

fn total_area(shapes: &[Shape]) -> f64 {
    shapes.iter().map(shape_area).sum()
}

/// Widens `b` (min x, min y, max x, max y) to hold a contour, arcs included.
fn grow(c: &Contour, b: &mut [f64; 4]) {
    let mut add = |x: f64, y: f64| {
        b[0] = b[0].min(x);
        b[1] = b[1].min(y);
        b[2] = b[2].max(x);
        b[3] = b[3].max(y);
    };
    for s in &c.segments {
        match *s {
            Segment::Line { from, to } => {
                add(from.x, from.y);
                add(to.x, to.y);
            }
            Segment::Arc {
                center,
                radius,
                start_deg,
                ..
            } => {
                let sweep = s.sweep_deg().unwrap_or(0.0);
                for deg in [start_deg, start_deg + sweep] {
                    add(
                        center.x + radius * deg.to_radians().cos(),
                        center.y + radius * deg.to_radians().sin(),
                    );
                }
                for k in 0..4 {
                    let a = 90.0 * f64::from(k);
                    let inside = if sweep >= 0.0 {
                        (a - start_deg).rem_euclid(360.0) <= sweep
                    } else {
                        (start_deg - a).rem_euclid(360.0) <= -sweep
                    };
                    if inside {
                        add(
                            center.x + radius * a.to_radians().cos(),
                            center.y + radius * a.to_radians().sin(),
                        );
                    }
                }
            }
        }
    }
}

fn bounds_of(shapes: &[Shape]) -> [f64; 4] {
    let mut b = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for (outer, _) in shapes {
        grow(outer, &mut b);
    }
    b
}

fn close(got: f64, want: f64, tolerance: f64, what: &str) {
    assert!(
        (got - want).abs() <= tolerance,
        "{what}: got {got}, want {want}"
    );
}

/// The shapes' summed area and bounding box (min x, min y, max x, max y), within `tolerance`
/// mm² for the area and 0.001 mm for the box.
fn check_within(shapes: &[Shape], area: f64, bounds: [f64; 4], tolerance: f64) {
    assert!(!shapes.is_empty(), "nothing was drawn");
    close(total_area(shapes), area, tolerance, "area");
    check_bounds(shapes, bounds);
}

fn check_bounds(shapes: &[Shape], bounds: [f64; 4]) {
    assert!(!shapes.is_empty(), "nothing was drawn");
    let got = bounds_of(shapes);
    for (g, w) in got.iter().zip(bounds) {
        assert!(
            (g - w).abs() <= 0.001,
            "bounding box {got:?}, want {bounds:?}"
        );
    }
}

fn check(shapes: &[Shape], area: f64, bounds: [f64; 4]) {
    check_within(shapes, area, bounds, 0.001);
}

fn has_note(out: &ReadOutcome, severity: Severity, text: &str) -> bool {
    out.notes
        .iter()
        .any(|n| n.severity == severity && n.message.contains(text))
}

// ---------------------------------------------------------------------------------------------
// FS and MO: coordinate formats and units (Layer Format 4.2, 4.3)
// ---------------------------------------------------------------------------------------------

#[test]
fn millimeter_coordinates_follow_the_format_digits() {
    // FSLAX24Y24: four decimals, so 15000 is 1.5 mm and 5000 (leading zero left out) is 0.5 mm.
    // A region from (1.5, 0.5) to (4.5, 2.5): 3 by 2 = 6 mm².
    let shapes = copper(
        "G36*\nX15000Y5000D02*\nG01*\nX45000Y5000D01*\nX45000Y25000D01*\nX15000Y25000D01*\n\
         X15000Y5000D01*\nG37*\n",
    );
    check(&shapes, 6.0, [1.5, 0.5, 4.5, 2.5]);
}

#[test]
fn a_three_three_format_in_inches_is_converted_to_millimeters() {
    // FSLAX33Y33 in inches: 1000 is 1.000 in = 25.4 mm and 500 is 0.5 in = 12.7 mm.
    // A region 1 in by 0.5 in: 25.4 * 12.7 = 322.58 mm².
    let shapes = copper_with(
        "%FSLAX33Y33*%\n%MOIN*%\n",
        "G36*\nX0Y0D02*\nG01*\nX1000Y0D01*\nX1000Y500D01*\nX0Y500D01*\nX0Y0D01*\nG37*\n",
    );
    check(&shapes, 322.58, [0.0, 0.0, 25.4, 12.7]);
}

#[test]
fn aperture_sizes_are_in_the_file_unit() {
    // MOIN: a round aperture of 1 in diameter flashed at the origin: pi * 12.7^2 = 506.707 mm².
    let shapes = copper_with("%FSLAX33Y33*%\n%MOIN*%\n", "%ADD10C,1*%\nD10*\nX0Y0D03*\n");
    check(&shapes, PI * 12.7 * 12.7, [-12.7, -12.7, 12.7, 12.7]);
}

#[test]
fn negative_coordinates_and_axes_left_out_repeat_the_last_value() {
    // A region from (-2, -1) to (2, 1), each side giving only the axis that changes:
    // 4 by 2 = 8 mm².
    let shapes = copper(
        "G36*\nX-20000Y-10000D02*\nG01*\nX20000D01*\nY10000D01*\nX-20000D01*\nY-10000D01*\nG37*\n",
    );
    check(&shapes, 8.0, [-2.0, -1.0, 2.0, 1.0]);
}

#[test]
fn trailing_zeros_left_out_are_put_back() {
    // Deprecated (8.2.1): FSTAX24Y24 leaves trailing zeros out, so with six digits "1" is
    // 100000 = 10 mm, "25" is 250000 = 25 mm and "2" is 20 mm. A region from (10, 10) to
    // (25, 20): 15 by 10 = 150 mm².
    let shapes = copper_with(
        "%FSTAX24Y24*%\n%MOMM*%\n",
        "G36*\nX1Y1D02*\nG01*\nX25Y1D01*\nX25Y2D01*\nX1Y2D01*\nX1Y1D01*\nG37*\n",
    );
    check(&shapes, 150.0, [10.0, 10.0, 25.0, 20.0]);
}

#[test]
fn a_file_without_a_unit_is_refused() {
    let text = layer_file(
        "Copper,L1,Top",
        "%FSLAX24Y24*%\n",
        "%ADD10C,1*%\nD10*\nX0Y0D03*\n",
    );
    let set = [SetFile {
        name: "top.gbr".into(),
        bytes: text.into_bytes(),
    }];
    assert!(read_set("top.gbr", &set).is_err());
}

// ---------------------------------------------------------------------------------------------
// Standard apertures and D03 flashes (4.4, 4.1.1)
// ---------------------------------------------------------------------------------------------

/// A flash at (10, 20) mm.
const AT: &str = "X100000Y200000";

#[test]
fn a_circle_aperture() {
    // Diameter 2: pi * 1^2 = 3.14159 mm², spanning 9..11 by 19..21.
    check(&flashed("%ADD10C,2*%\n", AT), PI, [9.0, 19.0, 11.0, 21.0]);
}

#[test]
fn a_circle_aperture_with_a_round_hole() {
    // Diameter 2 with a hole of 0.5: pi * (1^2 - 0.25^2) = 2.94524 mm².
    let shapes = flashed("%ADD10C,2X0.5*%\n", AT);
    check(&shapes, PI * 0.9375, [9.0, 19.0, 11.0, 21.0]);
    assert_eq!(shapes.first().map(|s| s.1.len()), Some(1));
}

#[test]
fn a_rectangle_aperture() {
    // 3 by 2: 6 mm², spanning 8.5..11.5 by 19..21.
    check(
        &flashed("%ADD10R,3X2*%\n", AT),
        6.0,
        [8.5, 19.0, 11.5, 21.0],
    );
}

#[test]
fn a_rectangle_aperture_with_a_round_hole() {
    // 3 by 2 less a hole of diameter 1: 6 - pi * 0.5^2 = 5.21460 mm².
    check(
        &flashed("%ADD10R,3X2X1*%\n", AT),
        6.0 - PI / 4.0,
        [8.5, 19.0, 11.5, 21.0],
    );
}

#[test]
fn an_obround_aperture_runs_along_its_longer_side() {
    // 3 by 1: a 2 by 1 rectangle between two half circles of radius 0.5 (a circle of area
    // pi * 0.25): 2 + 0.78540 = 2.78540 mm².
    let area = 2.0 + PI / 4.0;
    check(
        &flashed("%ADD10O,3X1*%\n", AT),
        area,
        [8.5, 19.5, 11.5, 20.5],
    );
    check(
        &flashed("%ADD10O,1X3*%\n", AT),
        area,
        [9.5, 18.5, 10.5, 21.5],
    );
}

#[test]
fn a_polygon_aperture_has_its_vertices_on_the_circle() {
    // P,3X6: six vertices on a circle of diameter 3, the first on the +x axis. A regular
    // hexagon of circumradius 1.5 has area 3 * sqrt(3) / 2 * 1.5^2 = 5.84567 mm²; its corners
    // at 0 and 60 degrees reach x = 1.5 and y = 1.5 * sin 60 = 1.29904.
    let hexagon = 3.0 * 3f64.sqrt() / 2.0 * 2.25;
    check(
        &flashed("%ADD10P,3X6*%\n", AT),
        hexagon,
        [8.5, 18.700_962, 11.5, 21.299_038],
    );
    // A third parameter turns it: P,3X4X45 is a square of circumradius 1.5 with corners at
    // 45 degrees, area 2 * 1.5^2 = 4.5 mm², reaching 1.5 * cos 45 = 1.06066 each way.
    check(
        &flashed("%ADD10P,3X4X45*%\n", AT),
        4.5,
        [8.939_340, 18.939_340, 11.060_660, 21.060_660],
    );
    // The fourth is a round hole of diameter 1: 5.84567 - pi * 0.25 = 5.06027 mm².
    check(
        &flashed("%ADD10P,3X6X0X1*%\n", AT),
        hexagon - PI / 4.0,
        [8.5, 18.700_962, 11.5, 21.299_038],
    );
}

#[test]
fn flashes_keep_the_axis_they_leave_out() {
    // Two 1 by 1 squares, at (1, 1) and (3, 1): the second flash gives only X.
    let shapes = copper("%ADD10R,1X1*%\nD10*\nX10000Y10000D03*\nX30000D03*\n");
    assert_eq!(shapes.len(), 2);
    check(&shapes, 2.0, [0.5, 0.5, 3.5, 1.5]);
}

// ---------------------------------------------------------------------------------------------
// Aperture macros (4.5)
// ---------------------------------------------------------------------------------------------

/// A macro named `M` made of `words` (each ending in `*`), as aperture D10 with `values`.
fn macro_flash(words: &str, values: &str) -> Vec<Shape> {
    flashed(&format!("%AMM*{words}%\n%ADD10M{values}*%\n"), "X0Y0")
}

#[test]
fn the_circle_primitive() {
    // 1,exposure,diameter,x,y: diameter 2 centered on (1, 0): pi mm², spanning 0..2 by -1..1.
    check(&macro_flash("1,1,2,1,0*", ""), PI, [0.0, -1.0, 2.0, 1.0]);
}

#[test]
fn the_vector_line_primitive() {
    // 20,exposure,width,x1,y1,x2,y2,rotation: width 0.5 from (0, 0) to (4, 0), square ends:
    // 4 * 0.5 = 2 mm².
    check(
        &macro_flash("20,1,0.5,0,0,4,0,0*", ""),
        2.0,
        [0.0, -0.25, 4.0, 0.25],
    );
    // Rotated 90 degrees about the macro's origin it stands along +y.
    check(
        &macro_flash("20,1,0.5,0,0,4,0,90*", ""),
        2.0,
        [-0.25, 0.0, 0.25, 4.0],
    );
}

#[test]
fn the_center_line_primitive() {
    // 21,exposure,width,height,x,y,rotation: 4 by 2 centered on (1, 1): 8 mm², x -1..3, y 0..2.
    check(
        &macro_flash("21,1,4,2,1,1,0*", ""),
        8.0,
        [-1.0, 0.0, 3.0, 2.0],
    );
    // Turned 90 degrees about the origin, (1, 1) goes to (-1, 1) and the 4 side stands along y:
    // x -2..0, y -1..3.
    check(
        &macro_flash("21,1,4,2,1,1,90*", ""),
        8.0,
        [-2.0, -1.0, 0.0, 3.0],
    );
}

#[test]
fn the_lower_left_line_primitive_is_still_read() {
    // Deprecated 22,exposure,width,height,x,y,rotation: the corner is the lower left one, so
    // 4 by 2 from (1, 1) spans x 1..5, y 1..3 (8 mm²).
    check(
        &macro_flash("22,1,4,2,1,1,0*", ""),
        8.0,
        [1.0, 1.0, 5.0, 3.0],
    );
}

#[test]
fn the_outline_primitive() {
    // 4,exposure,n,x0,y0,x1,y1,...,xn,yn,rotation with n = 3: the triangle (0,0) (4,0) (4,3),
    // closed by the last point (0,0): 4 * 3 / 2 = 6 mm².
    check(
        &macro_flash("4,1,3,0,0,4,0,4,3,0,0,0*", ""),
        6.0,
        [0.0, 0.0, 4.0, 3.0],
    );
}

#[test]
fn the_polygon_primitive() {
    // 5,exposure,vertices,x,y,diameter,rotation: a hexagon of diameter 3, as P,3X6: 5.84567 mm².
    check(
        &macro_flash("5,1,6,0,0,3,0*", ""),
        3.0 * 3f64.sqrt() / 2.0 * 2.25,
        [-1.5, -1.299_038, 1.5, 1.299_038],
    );
}

#[test]
fn the_thermal_primitive_has_four_pieces_and_two_gaps() {
    // 7,x,y,outer,inner,gap,rotation: outer diameter 4, inner 3, gap 0.5. The ring is
    // pi * (2^2 - 1.5^2) = 5.49779 mm²; each of the two gaps is a strip 0.5 wide across it.
    // A disc of radius R cut by such a strip has 2 * (h * sqrt(R^2 - h^2) + R^2 * asin(h / R))
    // inside the strip, with h = 0.25: 1.99477 for R = 2 and 1.49303 for R = 1.5, so each strip
    // takes 0.50174 from the ring. The pieces have 5.49779 - 2 * 0.50174 = 4.49428 mm². The
    // axes are cut, so the outer arcs reach only sqrt(2^2 - 0.25^2) = 1.98431.
    let shapes = macro_flash("7,0,0,4,3,0.5,0*", "");
    assert_eq!(shapes.len(), 4);
    check(
        &shapes,
        4.494_281,
        [-1.984_313, -1.984_313, 1.984_313, 1.984_313],
    );
}

#[test]
fn the_moire_primitive_is_still_read() {
    // Deprecated 6,x,y,outer diameter,ring thickness,gap,rings,crosshair thickness,
    // crosshair length,rotation: two rings and the two bars of the crosshair, whose length 6
    // gives the extent 3 each way.
    let shapes = macro_flash("6,0,0,5,0.5,0.5,2,0.1,6,0*", "");
    assert_eq!(shapes.len(), 4);
    check_bounds(&shapes, [-3.0, -3.0, 3.0, 3.0]);
}

#[test]
fn exposure_off_cuts_what_the_macro_drew_before() {
    // A 4 by 4 square less a 2 by 2 square centered in it: 16 - 4 = 12 mm².
    check(
        &macro_flash("21,1,4,4,0,0,0*21,0,2,2,0,0,0*", ""),
        12.0,
        [-2.0, -2.0, 2.0, 2.0],
    );
    // A ring of diameters 4 and 2: pi * (2^2 - 1^2) = 9.42478 mm². The reader flattens the
    // circles to combine them, so the area is good to 0.01 mm².
    check_within(
        &macro_flash("1,1,4,0,0*1,0,2,0,0*", ""),
        3.0 * PI,
        [-2.0, -2.0, 2.0, 2.0],
        0.01,
    );
}

#[test]
fn macro_variables_and_arithmetic() {
    // AD values give $1 = 2 and $2 = 1.5. Then $3 = $1 x $2 = 3, $4 = $3 + 1 = 4 and
    // $5 = ($4 - 1) / 2 = 1.5. The pieces:
    //   21,1,$3,$5,0,0,0   a 3 by 1.5 rectangle at the origin       4.5 mm², x -1.5..1.5
    //   1,1,$1,$3,0        a circle of diameter 2 centered on (3, 0)  pi mm², x 2..4
    //   21,1,1,1,-$3,0,0   a 1 by 1 square centered on (-3, 0)         1 mm², x -3.5..-2.5
    // Together 4.5 + pi + 1 = 8.64159 mm², spanning x -3.5..4, y -1..1.
    let shapes = macro_flash(
        "$3=$1x$2*$4=$3+1*$5=($4-1)/2*21,1,$3,$5,0,0,0*1,1,$1,$3,0*21,1,1,1,-$3,0,0*",
        ",2X1.5",
    );
    check(&shapes, 5.5 + PI, [-3.5, -1.0, 4.0, 1.0]);
}

#[test]
fn macro_sizes_are_in_the_file_unit() {
    // MOIN: a circle primitive of diameter 1 is 1 in = 25.4 mm: pi * 12.7^2 = 506.707 mm².
    let shapes = copper_with(
        "%FSLAX33Y33*%\n%MOIN*%\n",
        "%AMDOT*1,1,1,0,0*%\n%ADD10DOT*%\nD10*\nX0Y0D03*\n",
    );
    check(&shapes, PI * 12.7 * 12.7, [-12.7, -12.7, 12.7, 12.7]);
}

// ---------------------------------------------------------------------------------------------
// G01, G02, G03 and G75 (4.7, 4.8)
// ---------------------------------------------------------------------------------------------

#[test]
fn a_straight_draw_is_a_stadium() {
    // G01 from (0, 0) to (4, 0) with a round aperture of 0.5: a 4 by 0.5 rectangle and a
    // full circle of radius 0.25 at the two ends: 2 + pi * 0.0625 = 2.19635 mm².
    check(
        &drawn("X0Y0D02*\nG01*\nX40000Y0D01*\n"),
        2.0 + PI * 0.0625,
        [-0.25, -0.25, 4.25, 0.25],
    );
}

/// The area of a 0.5 mm stroke along an arc of radius 5 and `sweep` degrees: the ring piece
/// pi * sweep / 360 * (5.25^2 - 4.75^2) = pi * sweep / 360 * 5, and the round ends (one circle
/// of radius 0.25, pi * 0.0625 = 0.19635 mm²).
fn arc_stroke_area(sweep: f64) -> f64 {
    PI * sweep / 360.0 * 5.0 + PI * 0.0625
}

#[test]
fn a_counter_clockwise_quarter_arc_in_multi_quadrant_mode() {
    // G75 G03 from (5, 0) to (0, 5) with the center at start + (I, J) = (0, 0): a quarter of
    // a circle of radius 5. Area 3.92699 + 0.19635 = 4.12334 mm²; the ends' caps reach x and
    // y -0.25 and the ring 5.25.
    check(
        &drawn("X50000Y0D02*\nG75*\nG03X0Y50000I-50000J0D01*\n"),
        arc_stroke_area(90.0),
        [-0.25, -0.25, 5.25, 5.25],
    );
}

#[test]
fn a_clockwise_quarter_arc() {
    // G02 from (0, 5) to (5, 0) around (0, 0): the same quarter run the other way.
    check(
        &drawn("X0Y50000D02*\nG75*\nG02X50000Y0I0J-50000D01*\n"),
        arc_stroke_area(90.0),
        [-0.25, -0.25, 5.25, 5.25],
    );
}

#[test]
fn a_multi_quadrant_arc_can_be_longer_than_a_quarter() {
    // G75 G03 from (5, 0) around (0, 0) to (0, -5): counter-clockwise that is 270 degrees.
    // Area 11.78097 + 0.19635 = 11.97732 mm², reaching 5.25 each way (the arc passes +y and -x).
    check(
        &drawn("X50000Y0D02*\nG75*\nG03X0Y-50000I-50000J0D01*\n"),
        arc_stroke_area(270.0),
        [-5.25, -5.25, 5.25, 5.25],
    );
}

#[test]
fn a_multi_quadrant_arc_with_equal_ends_is_a_full_circle() {
    // G75 with the end at the start: a whole circle, a ring of 4.75..5.25:
    // pi * (5.25^2 - 4.75^2) = 15.70796 mm².
    check(
        &drawn("X50000Y0D02*\nG75*\nG03X50000Y0I-50000J0D01*\n"),
        PI * 5.0,
        [-5.25, -5.25, 5.25, 5.25],
    );
}

#[test]
fn a_single_quadrant_arc_takes_the_center_that_fits() {
    // Deprecated G74: I and J are distances. From (5, 0) to (0, 5) counter-clockwise with
    // I = 5, J = 0, the only center that makes a quarter turn is (0, 0).
    check(
        &drawn("G74*\nX50000Y0D02*\nG03X0Y50000I50000J0D01*\n"),
        arc_stroke_area(90.0),
        [-0.25, -0.25, 5.25, 5.25],
    );
}

// ---------------------------------------------------------------------------------------------
// Regions, G36 and G37 (4.10)
// ---------------------------------------------------------------------------------------------

#[test]
fn a_region_of_lines() {
    // A 4 by 3 rectangle: 12 mm². No aperture is needed for a region.
    check(
        &copper(
            "G36*\nX0Y0D02*\nG01*\nX40000Y0D01*\nX40000Y30000D01*\nX0Y30000D01*\nX0Y0D01*\nG37*\n",
        ),
        12.0,
        [0.0, 0.0, 4.0, 3.0],
    );
}

#[test]
fn a_region_with_an_arc_side() {
    // A line from (-2, 0) to (2, 0), then a counter-clockwise arc back around (0, 0): the upper
    // half of a circle of radius 2, pi * 4 / 2 = 6.28319 mm², y 0..2.
    check(
        &copper("G36*\nX-20000Y0D02*\nG01*\nX20000Y0D01*\nG75*\nG03X-20000Y0I-20000J0D01*\nG37*\n"),
        2.0 * PI,
        [-2.0, 0.0, 2.0, 2.0],
    );
}

#[test]
fn a_hole_is_cut_into_a_region_by_a_cut_in() {
    // A 10 by 10 outline with a 2 by 2 hole at (4..6, 4..6), reached by a cut-in along y = 5
    // from the left side. The outline runs counter-clockwise and the hole clockwise, and the
    // cut-in is walked in and back out: 100 - 4 = 96 mm².
    let shapes = copper(
        "G36*\nX0Y0D02*\nG01*\nX100000Y0D01*\nX100000Y100000D01*\nX0Y100000D01*\nX0Y50000D01*\n\
         X40000D01*\nY60000D01*\nX60000D01*\nY40000D01*\nX40000D01*\nY50000D01*\nX0D01*\nY0D01*\n\
         G37*\n",
    );
    check(&shapes, 96.0, [0.0, 0.0, 10.0, 10.0]);
}

#[test]
fn separate_contours_of_one_region_are_all_drawn() {
    // Two squares in one G36...G37: 1 by 1 at (0..1, 0..1) and 2 by 2 at (5..7, 0..2): 5 mm².
    check(
        &copper(
            "G36*\nX0Y0D02*\nG01*\nX10000D01*\nY10000D01*\nX0D01*\nY0D01*\n\
             X50000D02*\nX70000D01*\nY20000D01*\nX50000D01*\nY0D01*\nG37*\n",
        ),
        5.0,
        [0.0, 0.0, 7.0, 2.0],
    );
}

// ---------------------------------------------------------------------------------------------
// LP: polarity (4.9.2)
// ---------------------------------------------------------------------------------------------

#[test]
fn a_clear_object_takes_away_from_the_dark_before_it() {
    // A 4 by 4 square, a clear 2 by 2 square in its middle, and a dark 1 by 1 dot in that hole:
    // 16 - 4 + 1 = 13 mm².
    let shapes = copper(
        "%ADD10R,4X4*%\n%ADD11R,2X2*%\n%ADD12R,1X1*%\nD10*\nX0Y0D03*\n%LPC*%\nD11*\nX0Y0D03*\n\
         %LPD*%\nD12*\nX0Y0D03*\n",
    );
    check(&shapes, 13.0, [-2.0, -2.0, 2.0, 2.0]);
}

#[test]
fn a_clear_object_can_cut_a_corner() {
    // A 4 by 4 square about the origin and a clear 2 by 2 square centered on its corner
    // (2, 2), which takes away the 1 by 1 piece inside: 16 - 1 = 15 mm².
    let shapes =
        copper("%ADD10R,4X4*%\n%ADD11R,2X2*%\nD10*\nX0Y0D03*\n%LPC*%\nD11*\nX20000Y20000D03*\n");
    check(&shapes, 15.0, [-2.0, -2.0, 2.0, 2.0]);
}

#[test]
fn a_clear_object_does_not_take_away_from_the_dark_after_it() {
    // The clear 2 by 2 square comes first, so the dark 2 by 2 square drawn over it stays: 4 mm².
    let shapes = copper("%ADD10R,2X2*%\nD10*\n%LPC*%\nX0Y0D03*\n%LPD*%\nX0Y0D03*\n");
    check(&shapes, 4.0, [-1.0, -1.0, 1.0, 1.0]);
}

// ---------------------------------------------------------------------------------------------
// LM, LR, LS: transformations of flashes (4.9)
// ---------------------------------------------------------------------------------------------

/// A 2 by 1 bar centered on (2, 1), as aperture D10. Flashed at (10, 20) it spans
/// x 11..13, y 20.5..21.5 before any transformation.
const BAR: &str = "%AMBAR*21,1,2,1,2,1,0*%\n%ADD10BAR*%\nD10*\n";

fn bar_with(state: &str) -> Vec<Shape> {
    copper(&format!("{BAR}{state}{AT}D03*\n"))
}

#[test]
fn mirroring_flips_the_flash_about_its_origin() {
    // The bar's center (2, 1) goes to (-2, 1) under LMX, (2, -1) under LMY, (-2, -1) under LMXY.
    check(&bar_with("%LMN*%\n"), 2.0, [11.0, 20.5, 13.0, 21.5]);
    check(&bar_with("%LMX*%\n"), 2.0, [7.0, 20.5, 9.0, 21.5]);
    check(&bar_with("%LMY*%\n"), 2.0, [11.0, 18.5, 13.0, 19.5]);
    check(&bar_with("%LMXY*%\n"), 2.0, [7.0, 18.5, 9.0, 19.5]);
}

#[test]
fn rotation_turns_the_flash_counter_clockwise_about_its_origin() {
    // 90 degrees takes (x, y) to (-y, x): the center (2, 1) goes to (-1, 2) and the 2 by 1 bar
    // stands up, so x -1.5..-0.5 and y 1..3.
    check(&bar_with("%LR90*%\n"), 2.0, [8.5, 21.0, 9.5, 23.0]);
    // 45 degrees takes (x, y) to ((x - y), (x + y)) / sqrt(2). The bar's corners (1, 0.5),
    // (3, 0.5), (3, 1.5) and (1, 1.5) go to (0.35355, 1.06066), (1.76777, 2.47487),
    // (1.06066, 3.18198) and (-0.35355, 1.76777).
    check(
        &bar_with("%LR45*%\n"),
        2.0,
        [9.646_447, 21.060_660, 11.767_767, 23.181_981],
    );
}

#[test]
fn scaling_grows_the_flash_about_its_origin() {
    // LS2 doubles the bar: 4 by 2 centered on (4, 2), 8 mm², x 2..6, y 1..3 from the flash.
    check(&bar_with("%LS2*%\n"), 8.0, [12.0, 21.0, 16.0, 23.0]);
    // A circle of diameter 2 scaled by 0.5 has diameter 1: pi / 4 mm².
    check(
        &flashed("%ADD10C,2*%\n%LS0.5*%\n", AT),
        PI / 4.0,
        [9.5, 19.5, 10.5, 20.5],
    );
}

#[test]
fn mirroring_comes_before_rotation() {
    // LMX takes the center (2, 1) to (-2, 1); LR90 then takes that to (-1, -2), and the bar
    // stands up: x -1.5..-0.5, y -3..-1. (Rotating first would end at (1, 2).)
    check(&bar_with("%LMX*%\n%LR90*%\n"), 2.0, [8.5, 17.0, 9.5, 19.0]);
}

#[test]
fn the_transformations_stay_until_they_are_reset() {
    // The first flash is mirrored, turned and doubled; after LMN, LR0 and LS1 the second is
    // plain. LMX LR90 LS2: (2, 1) -> (-2, 1) -> (-1, -2) -> (-2, -4), the bar 4 by 2 stood up
    // (2 wide, 4 tall): x -3..-1, y -6..-2, around the flash at (10, 20).
    let shapes = copper(&format!(
        "{BAR}%LMX*%\n%LR90*%\n%LS2*%\n{AT}D03*\n%LMN*%\n%LR0*%\n%LS1*%\nX300000Y200000D03*\n"
    ));
    assert_eq!(shapes.len(), 2);
    check(&shapes[..1], 8.0, [7.0, 14.0, 9.0, 18.0]);
    // Plain, at (30, 20): x 31..33, y 20.5..21.5.
    check(&shapes[1..], 2.0, [31.0, 20.5, 33.0, 21.5]);
}

// ---------------------------------------------------------------------------------------------
// SR: step and repeat (4.11)
// ---------------------------------------------------------------------------------------------

#[test]
fn step_and_repeat_copies_a_block_of_objects_on_a_grid() {
    // SRX3Y2I5J4: three columns 5 mm apart, two rows 4 mm apart. A 1 by 1 square flashed at
    // (1, 1) inside it: squares at x = 1, 6, 11 and y = 1, 5, i.e. x 0.5..11.5 and y 0.5..5.5.
    // After %SR*% one more flash at (20, 20) is a single square.
    let shapes =
        copper("%ADD10R,1X1*%\nD10*\n%SRX3Y2I5J4*%\nX10000Y10000D03*\n%SR*%\nX200000Y200000D03*\n");
    assert_eq!(shapes.len(), 7);
    check(&shapes, 7.0, [0.5, 0.5, 20.5, 20.5]);
    check(&shapes[..6], 6.0, [0.5, 0.5, 11.5, 5.5]);
}

// ---------------------------------------------------------------------------------------------
// AB: block apertures (4.11)
// ---------------------------------------------------------------------------------------------

#[test]
fn a_block_aperture_draws_its_objects_at_every_flash() {
    // D12 holds two 1 by 1 squares, at (0, 0) and (2, 0). Flashed at (10, 10) and (10, 20) it
    // draws four squares: 4 mm², x 9.5..12.5, y 9.5..20.5.
    let shapes = copper(
        "%ADD10R,1X1*%\n%ABD12*%\nD10*\nX0Y0D03*\nX20000Y0D03*\n%AB*%\nD12*\nX100000Y100000D03*\n\
         X100000Y200000D03*\n",
    );
    assert_eq!(shapes.len(), 4);
    check(&shapes, 4.0, [9.5, 9.5, 12.5, 20.5]);
}

#[test]
fn blocks_can_hold_blocks() {
    // D12 is the pair of squares above; D13 holds D12 at (0, 0) and (0, 3), and is flashed at
    // (10, 10): squares at (10, 10), (12, 10), (10, 13) and (12, 13): 4 mm², x 9.5..12.5,
    // y 9.5..13.5.
    let shapes = copper(
        "%ADD10R,1X1*%\n%ABD12*%\nD10*\nX0Y0D03*\nX20000Y0D03*\n%AB*%\n%ABD13*%\nD12*\nX0Y0D03*\n\
         X0Y30000D03*\n%AB*%\nD13*\nX100000Y100000D03*\n",
    );
    assert_eq!(shapes.len(), 4);
    check(&shapes, 4.0, [9.5, 9.5, 12.5, 13.5]);
}

#[test]
fn a_block_keeps_its_own_polarity() {
    // Inside D12 a dark 2 by 2 square has a clear 1 by 1 square cut from its middle: 3 mm².
    // Flashed dark at (10, 10) it is dark again, x 9..11.
    let shapes = copper(
        "%ADD10R,2X2*%\n%ADD11R,1X1*%\n%ABD12*%\nD10*\nX0Y0D03*\n%LPC*%\nD11*\nX0Y0D03*\n%LPD*%\n\
         %AB*%\nD12*\nX100000Y100000D03*\n",
    );
    check(&shapes, 3.0, [9.0, 9.0, 11.0, 11.0]);
}

// ---------------------------------------------------------------------------------------------
// X2 file attributes decide the layer role (5.6.3, 5.6.4)
// ---------------------------------------------------------------------------------------------

/// A profile file: a 20 by 10 mm rectangle from (0, 0), drawn with a 0.1 mm aperture.
fn edge() -> (&'static str, String) {
    (
        "edge.gbr",
        layer_file(
            "Profile,NP",
            MM,
            "%ADD10C,0.1*%\nD10*\nX0Y0D02*\nG01*\nX200000Y0D01*\nX200000Y100000D01*\n\
             X0Y100000D01*\nX0Y0D01*\n",
        ),
    )
}

/// A dark 4 by 2 rectangle flashed at (10, 5).
const BLOCK: &str = "%ADD10R,4X2*%\nD10*\nX100000Y50000D03*\n";

fn openings(out: &ReadOutcome) -> Vec<Shape> {
    out.board
        .mask_openings
        .iter()
        .map(|o| (o.contour.clone(), o.holes.clone()))
        .collect()
}

#[test]
fn the_profile_gives_the_outline() {
    let out = read_files(&[edge()]);
    // 20 by 10 = 200 mm².
    let outline: Shape = (out.board.outline.outer.clone(), Vec::new());
    check_bounds(std::slice::from_ref(&outline), [0.0, 0.0, 20.0, 10.0]);
    close(shape_area(&outline), 200.0, 0.001, "outline area");
}

#[test]
fn the_file_function_gives_copper_layers_their_order_and_side() {
    for (kind, plane) in [("Signal", false), ("Plane", true)] {
        let file = |n: u32, function: &str| {
            layer_file(
                function,
                MM,
                &format!("%ADD10R,1X1*%\nD10*\nX{}Y0D03*\n", n * 100_000),
            )
        };
        // The entry is the bottom layer; the others come in any order. Each file's square sits at
        // x = 10 * L (millimeters).
        let out = read_files(&[
            ("c.gbr", file(3, "Copper,L3,Bot")),
            ("a.gbr", file(1, "Copper,L1,Top")),
            ("b.gbr", file(2, &format!("Copper,L2,Inr,{kind}"))),
        ]);
        let layers = &out.board.layers;
        assert_eq!(layers[0].side, Some(Side::Top));
        assert_eq!(layers[1].side, None);
        assert_eq!(layers[1].name, "In1.Cu");
        assert_eq!(layers[2].side, Some(Side::Bottom));
        assert!(matches!(layers[0].kind, LayerKind::Copper));
        assert_eq!(matches!(layers[1].kind, LayerKind::Plane), plane);
        assert!(matches!(layers[2].kind, LayerKind::Copper));
        let mut seen = 0;
        for item in &out.board.copper {
            if let CopperItem::Region { layer, contour, .. } = item {
                let x = 10.0 * (*layer as f64 + 1.0);
                check_bounds(
                    &[(contour.clone(), Vec::new())],
                    [x - 0.5, -0.5, x + 0.5, 0.5],
                );
                seen += 1;
            }
        }
        assert_eq!(seen, 3);
    }
}

#[test]
fn the_file_function_beats_the_file_name() {
    // The name says copper (KiCad's and Altium's usual GTL); the attribute says top legend.
    let out = read_files(&[(
        "board.gtl",
        layer_file("Legend,Top", MM, "%ADD10R,2X1*%\nD10*\nX100000Y50000D03*\n"),
    )]);
    assert!(regions(&out).is_empty());
    let found: Vec<(usize, Shape)> = out
        .board
        .graphics
        .iter()
        .filter_map(|g| match g {
            Graphic::Area {
                layer,
                contour,
                holes,
                ..
            } => Some((*layer, (contour.clone(), holes.clone()))),
            _ => None,
        })
        .collect();
    assert_eq!(found.len(), 1);
    let (layer, shape) = &found[0];
    assert!(matches!(
        out.board.layers[*layer].kind,
        LayerKind::Silkscreen
    ));
    assert_eq!(out.board.layers[*layer].side, Some(Side::Top));
    // 2 by 1 at (10, 5).
    check(std::slice::from_ref(shape), 2.0, [9.0, 4.5, 11.0, 5.5]);
}

#[test]
fn a_bottom_legend_and_a_bottom_mask_belong_to_the_bottom() {
    let out = read_files(&[
        (
            "silk.gbr",
            layer_file("Legend,Bot", MM, "%ADD10R,2X1*%\nD10*\nX100000Y50000D03*\n"),
        ),
        (
            "mask.gbr",
            layer_file(
                "Soldermask,Bot",
                MM,
                &format!("%TF.FilePolarity,Negative*%\n{BLOCK}"),
            ),
        ),
    ]);
    let silk = out
        .board
        .layers
        .iter()
        .find(|l| matches!(l.kind, LayerKind::Silkscreen));
    assert_eq!(silk.map(|l| l.side), Some(Some(Side::Bottom)));
    assert_eq!(out.board.mask_openings.len(), 1);
    assert_eq!(out.board.mask_openings[0].side, Side::Bottom);
}

#[test]
fn a_file_without_a_file_function_has_no_role() {
    // Neither the attribute, a job file nor the name says what this is, so it is left out.
    let plain = format!("{MM}{BLOCK}M02*\n");
    let top = ("top.gbr", layer_file("Copper,L1,Top", MM, BLOCK));
    let out = read_files(&[top, ("plain.gbr", plain.clone())]);
    assert_eq!(regions(&out).len(), 1);
    assert!(has_note(
        &out,
        Severity::Warning,
        "neither they nor the job file say what they are for"
    ));
    // Without any file known to be copper, this could be the copper, so the set is refused.
    let alone = [SetFile {
        name: "plain.gbr".into(),
        bytes: plain.into_bytes(),
    }];
    let refused = read_set("plain.gbr", &alone).map(|_| ());
    assert!(
        matches!(&refused, Err(e) if e.to_string().contains("cannot tell which layers")),
        "{refused:?}"
    );
}

#[test]
fn paste_is_noted_and_left_out() {
    let out = read_files(&[
        ("top.gbr", layer_file("Copper,L1,Top", MM, BLOCK)),
        ("paste.gbr", layer_file("Paste,Top", MM, BLOCK)),
    ]);
    assert!(has_note(&out, Severity::Info, "omitted (paste"));
    assert_eq!(regions(&out).len(), 1);
}

#[test]
fn a_positive_file_polarity_draws_the_copper_where_it_is_dark() {
    for polarity in ["", "%TF.FilePolarity,Positive*%\n"] {
        let out = read_files(&[
            (
                "top.gbr",
                layer_file("Copper,L1,Top", MM, &format!("{polarity}{BLOCK}")),
            ),
            edge(),
        ]);
        // The 4 by 2 rectangle at (10, 5): 8 mm².
        check(&regions(&out), 8.0, [8.0, 4.0, 12.0, 6.0]);
    }
}

#[test]
fn a_negative_file_polarity_draws_the_copper_where_it_is_not_dark() {
    // The dark rectangle is bare board; everything else of the 20 by 10 profile is copper:
    // 200 - 8 = 192 mm².
    let out = read_files(&[
        (
            "top.gbr",
            layer_file(
                "Copper,L1,Top",
                MM,
                &format!("%TF.FilePolarity,Negative*%\n{BLOCK}"),
            ),
        ),
        edge(),
    ]);
    check(&regions(&out), 192.0, [0.0, 0.0, 20.0, 10.0]);
}

#[test]
fn a_negative_layer_without_a_profile_is_left_out() {
    let out = read_files(&[(
        "top.gbr",
        layer_file(
            "Copper,L1,Top",
            MM,
            &format!("%TF.FilePolarity,Negative*%\n{BLOCK}"),
        ),
    )]);
    assert!(regions(&out).is_empty());
    assert!(has_note(
        &out,
        Severity::Dropped,
        "has no profile to take it from"
    ));
}

#[test]
fn the_polarity_of_a_solder_mask_file_says_what_its_dark_is() {
    // Positive (the default): dark is mask, so the openings are the profile less the dark
    // rectangle: 200 - 8 = 192 mm².
    let positive = read_files(&[
        ("mask.gbr", layer_file("Soldermask,Top", MM, BLOCK)),
        edge(),
    ]);
    check(&openings(&positive), 192.0, [0.0, 0.0, 20.0, 10.0]);
    let says = "mask.gbr states no polarity (.FilePolarity): it was read as positive";
    assert!(has_note(&positive, Severity::Warning, says));
    // Negative: dark is the openings: the 4 by 2 rectangle, 8 mm².
    let negative = read_files(&[
        (
            "mask.gbr",
            layer_file(
                "Soldermask,Top",
                MM,
                &format!("%TF.FilePolarity,Negative*%\n{BLOCK}"),
            ),
        ),
        edge(),
    ]);
    check(&openings(&negative), 8.0, [8.0, 4.0, 12.0, 6.0]);
    assert!(!has_note(&negative, Severity::Warning, says));
    assert_eq!(negative.board.mask_openings[0].side, Side::Top);
}
