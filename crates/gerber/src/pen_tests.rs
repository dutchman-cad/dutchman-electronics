//! What each object keeps of how it was drawn: the width of a round pen, and the part of its `.C`.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use super::*;

/// Objects of a hand-written file with these apertures: 10 is a circle of 0.5, 11 a rectangle.
fn objects(body: &str) -> Vec<Object> {
    let text = format!("%FSLAX46Y46*%\n%MOMM*%\n%ADD10C,0.5*%\n%ADD11R,1X1*%\n{body}M02*\n");
    read(text.as_bytes()).unwrap().objects
}

fn part(object: &Object) -> Option<&str> {
    object.part.as_deref()
}

#[test]
fn only_a_draw_with_a_circle_has_a_pen() {
    let found = objects(
        "D10*\nX0Y0D02*\nX2000000Y0D01*\n%LS2*%\nX0Y0D01*\n%LS1*%\nX0Y0D03*\n\
         D11*\nX2000000Y0D01*\nG36*\nX0Y0D02*\nX1000000Y0D01*\nX0Y1000000D01*\nX0Y0D01*\nG37*\n",
    );
    let pens: Vec<Option<f64>> = found.iter().map(|o| o.pen).collect();
    assert_eq!(pens, [Some(0.5), Some(1.0), None, None, None]);
}

#[test]
fn copies_keep_the_pen_and_the_part() {
    // A line of R1 repeated twice, then a block with a line of its own part and one without,
    // flashed twice as large for U1.
    let line = "X0Y0D02*\nX1000000Y0D01*\n";
    let found = objects(&format!(
        "D10*\n%TO.C,R1*%\n%SRX2Y1I5J0*%\n{line}%SR*%\n%TD*%\n\
         %ABD20*%\nD10*\n%TO.C,R2*%\n{line}%TD*%\n{line}%AB*%\n\
         D20*\n%LS2*%\n%TO.C,U1*%\nX0Y9000000D03*\n%TD*%\nX0Y0D03*\n"
    ));
    let kept: Vec<(Option<&str>, Option<f64>)> = found.iter().map(|o| (part(o), o.pen)).collect();
    assert_eq!(
        kept,
        [
            (Some("R1"), Some(0.5)),
            (Some("R1"), Some(0.5)),
            (Some("R2"), Some(1.0)),
            (Some("U1"), Some(1.0)),
            (Some("R2"), Some(1.0)),
            (None, Some(1.0)),
        ]
    );
}

#[test]
fn an_empty_part_is_none_and_regions_have_theirs() {
    let found = objects(
        "D10*\n%TO.C,*%\nX0Y0D03*\n%TO.C,C7*%\nG36*\nX0Y0D02*\nX1000000Y0D01*\n\
         X0Y1000000D01*\nX0Y0D01*\nG37*\nX0Y0D03*\n",
    );
    let parts: Vec<Option<&str>> = found.iter().map(part).collect();
    assert_eq!(parts, [None, Some("C7"), Some("C7")]);
}
