#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
//! The lines are KiCad 10.0.9's own, from the placement files of our CC0 board k10-fab-set
//! (`tests/fab-set`), or made from them by the one change a test names.
#![allow(clippy::panic)]

use super::*;

const TEXT: &str = "\
### Footprint positions - created on 2026-12-24T17:38:40 ###
### Printed by KiCad version 10.0.9
## Unit = mm, Angle = deg.
## Side : All
# Ref     Val        Package                PosX       PosY       Rot  Side
D1                   SOT                120.0000  -120.0000  -45.0000  bottom
R2        4k7        R_0603             120.0000  -110.0000   30.0000  bottom
C1        100n,_X7R  C_0603             110.0000  -120.0000   90.0000  top
## End
";
const CSV: &str = "\
Ref,Val,Package,PosX,PosY,Rot,Side
\"D1\",\"\",\"SOT\",120.000000,-120.000000,-45.000000,bottom
\"R2\",\"4k7\",\"R_0603\",120.000000,-110.000000,30.000000,bottom
\"C1\",\"100n, X7R\",\"C 0603\",110.000000,-120.000000,90.000000,top
";

fn csv(unit: &str) -> String {
    format!("## Unit = {unit}\n{CSV}")
}

fn parsed(text: &str) -> PlacementFile {
    read(text.as_bytes()).unwrap()
}

/// Designator, value, package, place, turn, and side.
type Row<'a> = (&'a str, &'a str, &'a str, (f64, f64), f64, Side);

fn rows(file: &PlacementFile) -> Vec<Row<'_>> {
    file.parts
        .iter()
        .map(|p| {
            (
                p.designator.as_str(),
                p.comment.as_str(),
                p.footprint.as_str(),
                (p.at.x, p.at.y),
                p.rotation_deg,
                p.side,
            )
        })
        .collect()
}

#[test]
fn the_text_form() {
    let file = parsed(TEXT);
    assert_eq!(
        rows(&file),
        [
            ("D1", "", "SOT", (120.0, -120.0), -45.0, Side::Bottom),
            ("R2", "4k7", "R_0603", (120.0, -110.0), 30.0, Side::Bottom),
            (
                "C1",
                "100n,_X7R",
                "C_0603",
                (110.0, -120.0),
                90.0,
                Side::Top
            ),
        ]
    );
    assert_eq!(file.bad.count, 0);
    assert!(file.text && file.other_columns.is_empty());
}

#[test]
fn an_empty_package_leaves_only_spaces() {
    let file = parsed(&TEXT.replace("4k7        R_0603 ", "4k7               "));
    assert_eq!(rows(&file)[1].1, "4k7");
    assert_eq!(rows(&file)[1].2, "");
    // Both empty.
    let file = parsed(&TEXT.replace("4k7        R_0603 ", "                  "));
    assert_eq!((rows(&file)[1].1, rows(&file)[1].2), ("", ""));
    assert_eq!(file.bad.count, 0);
}

#[test]
fn csv_with_a_stated_unit() {
    let file = parsed(&csv("mm"));
    assert_eq!(
        rows(&file),
        [
            ("D1", "", "SOT", (120.0, -120.0), -45.0, Side::Bottom),
            ("R2", "4k7", "R_0603", (120.0, -110.0), 30.0, Side::Bottom),
            (
                "C1",
                "100n, X7R",
                "C 0603",
                (110.0, -120.0),
                90.0,
                Side::Top
            ),
        ]
    );
    let inches = parsed(&csv("inches"));
    assert!((inches.parts[0].at.x - 3048.0).abs() < 1e-9);
}

#[test]
fn a_unit_is_never_guessed() {
    let error = read(CSV.as_bytes()).unwrap_err();
    assert!(error.contains("does not state the unit"), "{error}");
    let error = read(TEXT.replace("Unit = mm", "Unit = mils").as_bytes()).unwrap_err();
    assert!(error.contains("the unit \"mils\""), "{error}");
    let error = read(TEXT.replace("Angle = deg.", "Angle = rad").as_bytes()).unwrap_err();
    assert!(error.contains("not in degrees"), "{error}");
}

#[test]
fn other_separators_and_decimal_commas() {
    let semicolons = "## Unit = mm\nRef;Val;Package;PosX;PosY;Rot;Side\n\
                      \"C1\";\"100n; X7R\";C 0603;110,5;-120,25;90,0;top\n\
                      R1;10k;R_0603;110.5;-110;0;top\n";
    let file = parsed(semicolons);
    assert_eq!(
        rows(&file),
        [
            (
                "C1",
                "100n; X7R",
                "C 0603",
                (110.5, -120.25),
                90.0,
                Side::Top
            ),
            ("R1", "10k", "R_0603", (110.5, -110.0), 0.0, Side::Top),
        ]
    );
    let tabs = "## Unit = mm\r\nRef\tVal\tPackage\tPosX\tPosY\tRot\tSide\r\n\
                R1\t10k\tR_0603\t110,5\t-110\t0\tBottom\r\n";
    let file = parsed(tabs);
    assert_eq!(
        rows(&file),
        [("R1", "10k", "R_0603", (110.5, -110.0), 0.0, Side::Bottom)]
    );
}

#[test]
fn columns_in_another_order_and_unknown_ones() {
    let file = parsed(
        "## Unit = mm\nSide,Feeder,Ref,PosY,PosX,Rot,Note\ntop,12,R1,2,1,270,\"say \"\"hi\"\"\"\n",
    );
    assert_eq!(rows(&file), [("R1", "", "", (1.0, 2.0), -90.0, Side::Top)]);
    assert_eq!(file.other_columns, ["Feeder", "Note"]);
}

#[test]
fn a_missing_column_is_named() {
    let error = read(b"## Unit = mm\nRef,Val,Package,PosX,PosY\nR1,1,2,3,4\n").unwrap_err();
    assert!(error.contains("no column Rot or Side"), "{error}");
}

#[test]
fn what_is_a_placement_file() {
    assert!(looks_like_placement(TEXT.as_bytes()));
    assert!(looks_like_placement(CSV.as_bytes()));
    assert!(looks_like_placement(format!("\u{feff}{CSV}").as_bytes()));
    for other in [
        "",
        "Comment,Designator,Footprint,LibRef,Quantity\n",
        "See the columns Ref, PosX, and PosY.\n",
        "%FSLAX46Y46*%\n",
        "M48\nMETRIC\n",
        "# A title\n\nSome text\n# Ref PosX PosY\n",
    ] {
        assert!(!looks_like_placement(other.as_bytes()), "{other}");
    }
}

#[test]
fn broken_lines_are_counted_and_the_rest_is_kept() {
    let text = format!(
        "{}\"open,1,2,3,4,5,top\nR3,1,2\nR4,a,b,1e5,0,0,top\nR5,a,b,nan,0,0,top\n\
         R6,a,b,1,1,0,inner\n\"\",a,b,1,1,0,top\nR7,a,b,99999999999,1,0,top\nR8,a,b,5,6,0,top\n",
        csv("mm")
    );
    let file = parsed(&text);
    assert_eq!(file.parts.len(), 4);
    assert_eq!(file.parts[3].designator, "R8");
    assert_eq!((file.bad.count, file.without_name.count), (6, 1));
    assert_eq!(file.without_name.text(), "line 11");
    // Bytes that are not UTF-8, and a line of a million separators.
    let mut bytes = csv("mm").into_bytes();
    bytes.extend_from_slice(b"\xff\xfe\x00,,,\n");
    bytes.extend(std::iter::repeat_n(b',', 1_000_000));
    let file = read(&bytes).unwrap();
    assert_eq!((file.parts.len(), file.bad.count), (3, 2));
}

#[test]
fn two_hundred_thousand_lines_and_no_more() {
    let mut text = String::from("## Unit = mm\nRef,Val,Package,PosX,PosY,Rot,Side\n");
    for i in 0..200_002 {
        text.push_str(&format!("R{i},1k,R_0603,1.5,2.5,0,top\n"));
    }
    let file = parsed(&text);
    assert_eq!(file.parts.len(), 200_000);
    assert_eq!(file.over.count, 2);
}

const ROWS: &str = "## Unit = mm\nRef,Val,Package,PosX,PosY,Rot,Side\n";

/// A board of 100 x 50 mm from (0, 0) with the parts of these lines.
fn board(lines: &str) -> Board {
    Board {
        outline: board_model::Outline {
            outer: shape::rectangle(shape::pt(50.0, 25.0), 100.0, 50.0),
            cutouts: Vec::new(),
        },
        components: parsed(&format!("{ROWS}{lines}")).parts,
        ..Board::default()
    }
}

/// Applies files with these lines, `a.pos` and on, and gives the notes.
fn applied(board: &mut Board, files: &[&str], layers: bool) -> Vec<String> {
    let files: Vec<PlacementFile> = files
        .iter()
        .map(|lines| parsed(&format!("{ROWS}{lines}")))
        .collect();
    let named: Vec<(&str, &PlacementFile)> = ["a.pos", "b.pos"].into_iter().zip(&files).collect();
    let mut notes = Notes::default();
    apply(board, &named, layers, None, &mut notes);
    notes.list().iter().map(|n| n.message.clone()).collect()
}

#[test]
fn parts_of_one_name_in_a_component_layer_are_not_placed_again() {
    let mut set = board("MH,,Hole,10,10,0,top\nMH,,Hole,90,40,0,top\n");
    // The same two in the other order, and a third that the layer lacks.
    let lines = "MH,,Hole,90,40,0,top\nMH,,Hole,50,20,0,top\nMH,,Hole,10,10,0,top\n";
    let notes = applied(&mut set, &[lines], true);
    assert_eq!(set.components.len(), 3, "{notes:#?}");
    let places: Vec<(f64, f64)> = set.components.iter().map(|p| (p.at.x, p.at.y)).collect();
    assert_eq!(places, [(10.0, 10.0), (90.0, 40.0), (50.0, 20.0)]);
    assert!(!notes.iter().any(|n| n.contains("another place")));
    assert!(notes.iter().any(|n| n.contains("MH (3 lines)")));
    // Two files with the same parts of one name are the parts once.
    let mut set = board("");
    let lines = "MH,,Hole,10,10,0,top\nMH,,Hole,90,40,0,top\n";
    let back = "MH,,Hole,90,40,0,top\nMH,,Hole,10,10,0,top\n";
    let notes = applied(&mut set, &[lines, back], false);
    assert_eq!(set.components.len(), 2, "{notes:#?}");
    assert!(!notes.iter().any(|n| n.contains("another place")));
    assert!(notes.iter().any(|n| n.starts_with("placed 0 part(s)")));
}

#[test]
fn a_disagreement_names_what_was_kept() {
    let (mine, theirs) = ("R1,1k,R,10,10,0,top\n", "R1,1k,R,11,10,0,top\n");
    let mut set = board(mine);
    let notes = applied(&mut set, &[theirs, theirs], true);
    for file in ["a.pos", "b.pos"] {
        let wanted = format!("{file} has another place than the component layers for 1 part(s)");
        assert!(notes.iter().any(|n| n.starts_with(&wanted)), "{notes:#?}");
    }
    assert!(!notes.iter().any(|n| n.contains("read before it")));
    assert_eq!(set.components[0].at, shape::pt(10.0, 10.0));
    let mut set = board("");
    let notes = applied(&mut set, &[mine, theirs], false);
    let wanted = "b.pos has another place than the placement file read before it for 1 part(s)";
    assert!(notes.iter().any(|n| n.starts_with(wanted)), "{notes:#?}");
    assert_eq!(set.components[0].at, shape::pt(10.0, 10.0));
}

#[test]
fn the_nearest_part_of_a_name_is_taken_within_the_limit() {
    let parts = board("MH,,,10,10,0,top\nMH,,,90,40,0,top\nMH,,,50,20,0,top\n").components;
    let mut list = vec![0, 1, 2];
    let mut checks = PairChecks {
        left: 8,
        omitted: false,
    };
    let at = shape::pt(11.0, 10.0);
    let mut take = |within: f64| take_nearest(&mut list, &parts, at, within, &mut checks);
    assert_eq!(take(SAME_PLACE), None);
    assert_eq!(take(f64::INFINITY), Some(0));
    assert_eq!(take(f64::INFINITY), Some(2));
    // Past the limit they are paired without a look at their places.
    assert_eq!(take(SAME_PLACE), None);
    assert_eq!(take(f64::INFINITY), Some(1));
    assert_eq!(take(f64::INFINITY), None);
    assert!(checks.omitted);
}
