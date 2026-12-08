//! The drill file reader against small hand-written XNC (Excellon) files, read through the
//! public API as a set of one profile layer and one drill file. Every number below is worked
//! by hand from the file's text; the files are original and released under CC0 1.0.

#![allow(clippy::panic)]

use board_model::{CopperItem, Hole, Point, ReadOutcome, Severity};
use gerber::{read_set, SetFile};

const PROFILE: &str = "%TF.FileFunction,Profile,NP*%\n%FSLAX46Y46*%\n%MOMM*%\n%ADD10C,0.1*%\n\
    D10*\nX0Y0D02*\nG01*\nX20000000Y0D01*\nX20000000Y20000000D01*\nX0Y20000000D01*\nX0Y0D01*\nM02*\n";

const TOL: f64 = 1e-3;

fn set(drill_name: &str, drill: &str) -> ReadOutcome {
    let files = vec![
        SetFile {
            name: "board-Edge_Cuts.gbr".into(),
            bytes: PROFILE.as_bytes().to_vec(),
        },
        SetFile {
            name: drill_name.into(),
            bytes: drill.as_bytes().to_vec(),
        },
    ];
    read_set("board-Edge_Cuts.gbr", &files).unwrap_or_else(|e| panic!("{e}"))
}

/// One hole the reader made: its center, its shape and whether it is plated.
type Found = (Point, Hole, bool);

fn holes(out: &ReadOutcome) -> Vec<Found> {
    out.board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::PolygonPad {
                at,
                hole: Some(hole),
                plated,
                ..
            } => Some((*at, *hole, *plated)),
            CopperItem::Via { at, drill, .. } => {
                Some((*at, Hole::Round { diameter: *drill }, true))
            }
            _ => None,
        })
        .collect()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= TOL
}

fn round(f: &Found, x: f64, y: f64, d: f64) {
    let (at, hole, _) = f;
    assert!(
        close(at.x, x) && close(at.y, y),
        "at ({}, {}), not ({x}, {y})",
        at.x,
        at.y
    );
    match hole {
        Hole::Round { diameter } => assert!(close(*diameter, d), "diameter {diameter}, not {d}"),
        other => panic!("{other:?}, not a round hole"),
    }
}

/// A slot from (x1, y1) to (x2, y2), `w` wide: centered between them, `w` longer than they
/// are apart, turned along them (half a turn is the same slot).
fn slot(f: &Found, (x1, y1): (f64, f64), (x2, y2): (f64, f64), w: f64) {
    let (at, hole, _) = f;
    assert!(
        close(at.x, (x1 + x2) / 2.0) && close(at.y, (y1 + y2) / 2.0),
        "center ({}, {})",
        at.x,
        at.y
    );
    let Hole::Slot {
        width,
        length,
        rotation_deg,
    } = *hole
    else {
        panic!("{hole:?}, not a slot");
    };
    assert!(close(width, w), "width {width}, not {w}");
    let along = (x2 - x1).hypot(y2 - y1);
    assert!(
        close(length, along + w),
        "length {length}, not {}",
        along + w
    );
    let turn = (y2 - y1).atan2(x2 - x1).to_degrees();
    let off = (rotation_deg - turn).rem_euclid(180.0);
    assert!(
        off.min(180.0 - off) < TOL,
        "turned {rotation_deg}, not {turn}"
    );
}

fn note(out: &ReadOutcome, severity: Severity, text: &str) -> bool {
    out.notes
        .iter()
        .any(|n| n.severity == severity && n.message.contains(text))
}

fn warned(out: &ReadOutcome, text: &str) -> bool {
    note(out, Severity::Warning, text)
}

#[test]
fn metric_holes_with_tool_changes_modal_coordinates_and_comments() {
    let out = set(
        "board-PTH.drl",
        "M48\n; a comment\n;FORMAT={-:-/ absolute / metric / decimal}\nMETRIC\nT01C0.8\nT02C1.25\n%\n\
         ; another comment\n\nG05\nT01\nX10.0Y20.0\nX11.5\nY-3.25\nT02\nX0.5Y0.5\nT01\nX-2.0Y4.0\nM30\n\
         X99.0Y99.0\n",
    );
    let found = holes(&out);
    assert_eq!(found.len(), 5, "{found:?}");
    round(&found[0], 10.0, 20.0, 0.8);
    // X alone keeps the Y before it; Y alone keeps the X before that.
    round(&found[1], 11.5, 20.0, 0.8);
    round(&found[2], 11.5, -3.25, 0.8);
    round(&found[3], 0.5, 0.5, 1.25);
    round(&found[4], -2.0, 4.0, 0.8);
    assert!(found.iter().all(|f| f.2));
}

#[test]
fn inch_coordinates_and_tools_are_converted_to_mm() {
    let out = set(
        "board-PTH.drl",
        "M48\nINCH\nT1C0.04\n%\nT1\nX1.0Y0.5\nX.25\nY-0.1\nM30\n",
    );
    let found = holes(&out);
    assert_eq!(found.len(), 3, "{found:?}");
    round(&found[0], 25.4, 12.7, 1.016);
    round(&found[1], 6.35, 12.7, 1.016);
    round(&found[2], 6.35, -2.54, 1.016);
}

#[test]
fn zero_suppression_words_after_the_unit_are_read() {
    for (header, scale) in [
        ("METRIC,LZ", 1.0),
        ("METRIC,TZ", 1.0),
        ("INCH,LZ", 25.4),
        ("INCH,TZ", 25.4),
    ] {
        let out = set(
            "board-PTH.drl",
            &format!("M48\n{header}\nT1C0.5\n%\nT1\nX2.0Y3.0\nM30\n"),
        );
        let found = holes(&out);
        assert_eq!(found.len(), 1, "{header}: {found:?}");
        round(&found[0], 2.0 * scale, 3.0 * scale, 0.5 * scale);
    }
}

#[test]
fn a_tool_declaration_may_carry_feed_and_speed_after_its_diameter() {
    let out = set(
        "board-PTH.drl",
        "M48\nMETRIC\nT01C0.6F200S65\nT02F00S00C0.9\n%\nT01\nX1.0Y1.0\nT02\nX2.0Y2.0\nM30\n",
    );
    let found = holes(&out);
    assert_eq!(found.len(), 2, "{found:?}");
    round(&found[0], 1.0, 1.0, 0.6);
    round(&found[1], 2.0, 2.0, 0.9);
}

#[test]
fn fixed_format_leading_zero_coordinates_follow_file_format() {
    // 3:3 with leading zeros kept: the digits are padded on the right to six, then split.
    let out = set(
        "board-PTH.drl",
        "M48\n;FILE_FORMAT=3:3\nMETRIC,LZ\nT1C0.5\n%\nT1\nX0015Y00025\nX010Y-0105\nM30\n",
    );
    let found = holes(&out);
    assert_eq!(found.len(), 2, "{found:?}");
    round(&found[0], 1.5, 0.25, 0.5);
    round(&found[1], 10.0, -10.5, 0.5);
}

#[test]
fn coordinates_without_a_decimal_point_that_we_cannot_read_leave_the_file_out() {
    // Trailing zeros kept (TZ), and no format at all: the file is left out, with a warning.
    for text in [
        "M48\n;FILE_FORMAT=3:3\nMETRIC,TZ\nT1C0.5\n%\nT1\nX1500Y250\nM30\n",
        "M48\nMETRIC,LZ\nT1C0.5\n%\nT1\nX0015Y00025\nM30\n",
        "M48\nINCH\nT1C0.02\n%\nT1\nX10000Y5000\nM30\n",
    ] {
        let out = set("board-PTH.drl", text);
        assert!(holes(&out).is_empty(), "{text}");
        assert!(
            warned(&out, "board-PTH.drl was left out"),
            "{:#?}",
            out.notes
        );
    }
}

#[test]
fn plating_from_the_x2_attribute() {
    let plated = holes(&set(
        "a.drl",
        "M48\n; #@! TF.FileFunction,Plated,1,2,PTH\nMETRIC\nT1C0.8\n%\nT1\nX1.0Y1.0\nM30\n",
    ));
    assert_eq!(plated.len(), 1);
    assert!(plated[0].2);
    let unplated = holes(&set(
        "a.drl",
        "M48\n; #@! TF.FileFunction,NonPlated,1,2,NPTH\nMETRIC\nT1C0.8\n%\nT1\nX1.0Y1.0\nM30\n",
    ));
    assert_eq!(unplated.len(), 1);
    assert!(!unplated[0].2);
}

#[test]
fn plating_from_the_type_comment_has_an_info_note() {
    let out = set(
        "a.drl",
        "M48\n;TYPE=PLATED\nMETRIC\nT1C0.8\n%\nT1\nX1.0Y1.0\nM30\n",
    );
    assert!(holes(&out)[0].2);
    assert!(note(
        &out,
        Severity::Info,
        "plating taken from the ;TYPE= comment"
    ));
    let out = set(
        "a.drl",
        "M48\n;TYPE=NON_PLATED\nMETRIC\nT1C0.8\n%\nT1\nX1.0Y1.0\nM30\n",
    );
    assert!(!holes(&out)[0].2);
}

#[test]
fn plating_from_the_file_name_has_a_warning() {
    let text = "M48\nMETRIC\nT1C0.8\n%\nT1\nX1.0Y1.0\nM30\n";
    for (name, plated, says) in [
        ("board-PTH.drl", true, "plated (-PTH)"),
        ("board-NPTH.drl", false, "unplated (-NPTH)"),
    ] {
        let out = set(name, text);
        let found = holes(&out);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].2, plated, "{name}");
        assert!(warned(&out, says), "{:#?}", out.notes);
    }
}

#[test]
fn a_file_that_says_nothing_of_plating_is_read_unplated_with_a_warning() {
    let out = set("board.drl", "M48\nMETRIC\nT1C0.8\n%\nT1\nX1.0Y1.0\nM30\n");
    let found = holes(&out);
    assert_eq!(found.len(), 1);
    assert!(!found[0].2);
    assert!(warned(&out, "does not say whether its holes are plated"));
}

#[test]
fn g85_slots_in_metric_and_inch_with_modal_coordinates() {
    let out = set(
        "a.drl",
        "M48\n; #@! TF.FileFunction,NonPlated,1,2,NPTH\nMETRIC\nT1C0.8\n%\nT1\n\
         X1.0Y2.0G85X4.0Y6.0\nX10.0Y2.0G85X14.0\nX20.0Y1.0G85Y5.0\nX30.0Y30.0\nM30\n",
    );
    let found = holes(&out);
    assert_eq!(found.len(), 4, "{found:?}");
    // 3-4-5: length 5.8 at atan2(4, 3) = 53.130 degrees.
    slot(&found[0], (1.0, 2.0), (4.0, 6.0), 0.8);
    // The end keeps the start's Y when it gives only X, and the start's X when only Y.
    slot(&found[1], (10.0, 2.0), (14.0, 2.0), 0.8);
    slot(&found[2], (20.0, 1.0), (20.0, 5.0), 0.8);
    // A hit after a slot starts from the slot's end, modally, and is round.
    round(&found[3], 30.0, 30.0, 0.8);

    let out = set(
        "a.drl",
        "M48\n; #@! TF.FileFunction,NonPlated,1,2,NPTH\nINCH\nT1C0.04\n%\nT1\nX1.0Y1.0G85X2.0Y1.0\nM30\n",
    );
    slot(&holes(&out)[0], (25.4, 25.4), (50.8, 25.4), 1.016);
}

#[test]
fn a_routed_straight_slot_is_a_slot() {
    let out = set(
        "a.drl",
        "M48\n; #@! TF.FileFunction,NonPlated,1,2,NPTH\nMETRIC\nT1C0.8\nT2C1.0\n%\nT1\nX5.0Y5.0\n\
         G00X1.0Y2.0\nM15\nG01X4.0Y6.0\nM16\nT2\nG00X10.0Y10.0\nM15\nG01X10.0Y13.0\nM16\nG05\nM30\n",
    );
    let found = holes(&out);
    assert_eq!(found.len(), 3, "{found:?}");
    round(&found[0], 5.0, 5.0, 0.8);
    slot(&found[1], (1.0, 2.0), (4.0, 6.0), 0.8);
    slot(&found[2], (10.0, 10.0), (10.0, 13.0), 1.0);
    assert!(!out.notes.iter().any(|n| n.message.contains("rout path")));
}

#[test]
fn a_route_that_is_not_one_straight_line_is_left_out_with_a_counted_note() {
    let out = set(
        "a.drl",
        "M48\n; #@! TF.FileFunction,NonPlated,1,2,NPTH\nMETRIC\nT1C0.8\n%\nT1\n\
         G00X1.0Y1.0\nM15\nG01X5.0Y1.0\nG01X5.0Y5.0\nM16\n\
         G00X10.0Y10.0\nM15\nG02X12.0Y12.0A2.0\nM16\n\
         G00X20.0Y20.0\nM15\nG01X22.0Y20.0\nM16\nM30\n",
    );
    let found = holes(&out);
    assert_eq!(found.len(), 1, "{found:?}");
    slot(&found[0], (20.0, 20.0), (22.0, 20.0), 0.8);
    assert!(
        warned(
            &out,
            "2 rout path(s) that are not one straight line were left out"
        ),
        "{:#?}",
        out.notes
    );
}

#[test]
fn a_hit_after_a_route_needs_g05_to_go_on_drilling() {
    let out = set(
        "a.drl",
        "M48\n; #@! TF.FileFunction,Plated,1,2,PTH\nMETRIC\nT1C0.8\n%\nT1\n\
         G00X1.0Y1.0\nM15\nG01X3.0Y1.0\nM16\nG05\nX7.0Y8.0\nM30\n",
    );
    let found = holes(&out);
    assert_eq!(found.len(), 2, "{found:?}");
    slot(&found[0], (1.0, 1.0), (3.0, 1.0), 0.8);
    round(&found[1], 7.0, 8.0, 0.8);
}

#[test]
fn the_end_of_the_file_without_m30_and_with_crlf_lines() {
    let out = set(
        "a.drl",
        "M48\r\nMETRIC\r\nT1C0.8\r\n%\r\nT1\r\nX1.0Y1.0\r\nX2.0\r\n",
    );
    let found = holes(&out);
    assert_eq!(found.len(), 2, "{found:?}");
    round(&found[0], 1.0, 1.0, 0.8);
    round(&found[1], 2.0, 1.0, 0.8);
}

#[test]
fn fmat_and_g90_are_ignored() {
    let out = set(
        "a.drl",
        "M48\nFMAT,2\nMETRIC\nT1C0.8\n%\nG90\nG05\nT1\nX1.0Y1.0\nM30\n",
    );
    let found = holes(&out);
    assert_eq!(found.len(), 1, "{found:?}");
    round(&found[0], 1.0, 1.0, 0.8);
    assert!(!warned(&out, "not defined by XNC"));
}

#[test]
fn unsupported_lines_and_toolless_holes_are_counted_in_notes() {
    let out = set(
        "a.drl",
        "M48\nMETRIC\nT1C0.8\n%\nX3.0Y3.0\nM99\nT1\nX1.0Y1.0\nM98\nM30\n",
    );
    let found = holes(&out);
    assert_eq!(found.len(), 1, "{found:?}");
    round(&found[0], 1.0, 1.0, 0.8);
    assert!(
        warned(&out, "2 line(s) not defined by XNC were skipped"),
        "{:#?}",
        out.notes
    );
    assert!(warned(
        &out,
        "1 hole(s) before any tool was selected were left out"
    ));
}

#[test]
fn a_tool_that_was_never_declared_leaves_the_file_out() {
    let out = set("a.drl", "M48\nMETRIC\nT1C0.8\n%\nT2\nX1.0Y1.0\nM30\n");
    assert!(holes(&out).is_empty());
    assert!(warned(&out, "a.drl was left out"), "{:#?}", out.notes);
}
