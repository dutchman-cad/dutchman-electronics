#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
//! The lines are KiCad 10.0.9's own, from the netlists of our CC0 boards k10-fab-set and
//! k10-all-features, or made from them by the one change a test names.
#![allow(clippy::panic)]

use super::*;

const HEAD: &str = "P  JOB   k10-fab-set\nP  CODE  00\nP  UNITS CUST 0\nP  arrayDim   N\n\
                    P  VER   IPC-D-356A\nP  IMAGE PRIMARY\n";
const J1: &str = "317GND              J1    -2    D0394PA00X+012811Y+007874X0709Y0000R000 S0      ";
const R2: &str = "327SIG              R2    -1          A02X+007601Y+007717X0315Y0354R330 S1      ";
const VIA: &str =
    "317SIG              VIA        MD0157PA00X+005512Y+007874X0315Y0000R000 S3      ";
const H1: &str = "367N/C              H1         MD1260UA00X+018110Y+010236X1260Y0000R000 S0      ";
const BLIND: &str =
    "307SIG              VIA        MD0157PA02X+049213Y-059055               S3L02L03";

fn list(lines: &[&str]) -> Netlist {
    read(format!("{HEAD}{}\n999\n", lines.join("\n")).as_bytes()).unwrap()
}

#[test]
fn the_columns_of_each_kind_of_point() {
    let list = list(&[J1, R2, VIA, H1, BLIND]);
    assert_eq!(list.points.len(), 5);
    assert_eq!((list.bad.count, list.unknown.count), (0, 0));
    assert!(list.ended);
    let near = |a: f64, b: f64| (a - b).abs() < 0.0013;
    let p = &list.points[0];
    assert_eq!(p.line, 7);
    assert_eq!(p.net.as_deref(), Some("GND"));
    assert_eq!(
        (p.part.as_deref(), p.pin.as_deref()),
        (Some("J1"), Some("2"))
    );
    // The pad is at (32.54, 20) mm from the board's drill and place origin; its hole is 1 mm.
    assert!(near(p.at.x, 32.54) && near(p.at.y, 20.0), "{:?}", p.at);
    assert!(near(p.hole.unwrap(), 1.0) && p.plated && p.access == 0);
    let p = &list.points[1];
    assert_eq!((p.hole, p.plated, p.access), (None, false, 2));
    assert!(near(p.at.x, 19.30718) && near(p.at.y, 19.6), "{:?}", p.at);
    // A via belongs to no part.
    let p = &list.points[2];
    assert_eq!((p.part.as_deref(), p.pin.as_deref()), (None, None));
    // `N/C` is no net, and `U` an unplated hole.
    let p = &list.points[3];
    assert_eq!((p.net.as_deref(), p.part.as_deref()), (None, Some("H1")));
    assert!(!p.plated && near(p.hole.unwrap(), 3.2));
    let p = &list.points[4];
    assert_eq!(p.access, 2);
    assert!(near(p.at.y, -150.0), "{:?}", p.at);
}

#[test]
fn a_long_name_stands_in_the_header() {
    let named = "P  NNAMEM0000 /Power?stage/SUPPLY_24V_FILTERED                                  ";
    let point = R2.replace("SIG  ", "M0000");
    let a = list(&[named, &point]);
    assert_eq!(
        a.points[0].net.as_deref(),
        Some("/Power?stage/SUPPLY_24V_FILTERED")
    );
    // Without that line the name is the net's own (KiCad writes a net called M0000 so).
    let b = list(&[&point]);
    assert_eq!(b.points[0].net.as_deref(), Some("M0000"));
    // A second name for one stand-in, and a stand-in without a name, are counted.
    let c = list(&[named, "P  NNAMEM0000 OTHER", "P  NNAMEM0001", &point]);
    assert_eq!(c.points[0].net, a.points[0].net);
    assert_eq!((c.bad.count, c.bad.text().as_str()), (2, "lines 8 and 9"));
}

#[test]
fn a_damaged_line_is_counted_and_never_guessed() {
    let shifted = J1.replace("J1    -2", "J1   -2");
    let oversized = J1.replace("X+012811", "X+9999999999");
    let bad = [
        J1[..50].to_string(),
        shifted,
        oversized,
        J1.replace("X+012811", "X 012811"),
        J1.replace("D0394P", "D0394Q"),
        J1.replace("GND", "\u{e9}ND"),
        J1.replace("GND", "   "),
    ];
    let lines: Vec<&str> = bad.iter().map(String::as_str).chain([J1]).collect();
    let found = list(&lines);
    assert_eq!(found.points.len(), 1);
    assert_eq!(found.bad.count, 7);
    assert_eq!(found.bad.text(), "lines 7, 8, 9, 10, 11, 12, and 13");
    let found = list(&["318GND", "nonsense", "\u{1F600}"]);
    assert_eq!((found.unknown.count, found.points.len()), (3, 0));
}

#[test]
fn units_and_the_end_are_needed() {
    let metric = format!("{HEAD}{J1}\n999\n").replace("CUST 0", "CUST 1");
    assert!(read(metric.as_bytes()).unwrap_err().contains("CUST 1"));
    let none = format!("{HEAD}{J1}\n999\n").replace("P  UNITS CUST 0\n", "");
    assert!(read(none.as_bytes()).unwrap_err().contains("no units"));
    let two = format!("{HEAD}P  UNITS CUST 1\n{J1}\n999\n");
    assert!(read(two.as_bytes()).unwrap_err().contains("two different"));
    let cut = read(format!("{HEAD}{J1}\n").as_bytes()).unwrap();
    assert!(!cut.ended && cut.points.len() == 1);
    let after = read(format!("{HEAD}{J1}\n999\n\n{J1}\n").as_bytes()).unwrap();
    assert_eq!((after.points.len(), after.after_end.count), (1, 1));
}

#[test]
fn a_file_is_known_by_its_first_lines() {
    assert!(looks_like_netlist(HEAD.as_bytes()));
    assert!(looks_like_netlist(b"\n\nP  VER   IPC-D-356A\r\n"));
    assert!(!looks_like_netlist(J1.as_bytes()));
    assert!(!looks_like_netlist(b"P  JOB   something else\n"));
    assert!(!looks_like_netlist(b"Read me\nP  UNITS CUST 0\n"));
    assert!(!looks_like_netlist(b""));
}

/// The holes of k10-fab-set as its drill files have them.
fn holes() -> Vec<(Point, f64)> {
    [
        (114.0, -110.0, 0.4),
        (130.0, -110.0, 1.0),
        (132.54, -110.0, 1.0),
        (146.0, -104.0, 3.2),
    ]
    .map(|(x, y, d)| (shape::pt(x, y), d))
    .to_vec()
}

#[test]
fn the_origin_is_found_only_where_all_holes_agree() {
    let first = J1.replace("-2", "-1").replace("X+012811", "X+011811");
    let points = list(&[VIA, &first, J1, H1]);
    let Origin::Moved(by) = origin(&points, &holes()) else {
        panic!("not moved");
    };
    assert!((by.x - 100.0).abs() < 0.0013 && (by.y + 130.0).abs() < 0.0013);
    let moved: Vec<(Point, f64)> = holes()
        .iter()
        .map(|(p, d)| (shape::pt(p.x - 100.0, p.y + 130.0), *d))
        .collect();
    assert_eq!(origin(&points, &moved), Origin::Same);
    // One hole more, one less, or one of another width: nothing says where the origin is.
    let mut more = holes();
    more.push((shape::pt(120.0, -105.0), 1.0));
    assert_eq!(origin(&points, &more), Origin::Other);
    assert_eq!(origin(&points, &holes()[..3]), Origin::Other);
    let mut wider = holes();
    wider[2].1 = 1.1;
    assert_eq!(origin(&points, &wider), Origin::Other);
    // Two holes can lie on two others by chance.
    assert_eq!(origin(&list(&[&first, J1]), &holes()[1..3]), Origin::Other);
    // Without a hole there is nothing to find it by.
    assert_eq!(origin(&list(&[R2]), &holes()), Origin::Same);
}

#[test]
fn names_kicad_changes_are_still_the_same() {
    assert!(same_name("/Power stage/X", "/Power?stage/X"));
    assert!(same_name("sig", "SIG"));
    assert!(!same_name("SIG", "SIG2") && !same_name("SIG2", "SIG"));
    let long = format!("/very/long/{}_END", "x".repeat(80));
    let cut = format!("{}_END", "x".repeat(54));
    assert_eq!(cut.len(), LONGEST_NAME);
    assert!(same_name(&long, &cut));
}

#[test]
fn a_million_lines_are_bounded() {
    let mut text = String::from(HEAD);
    for i in 0..MAX_POINTS + 5 {
        let x = format!("X+{:06}", i % 1_000_000);
        text.push_str(&J1.replace("X+012811", &x));
        text.push('\n');
    }
    text.push_str("999\n");
    let list = read(text.as_bytes()).unwrap();
    assert_eq!((list.points.len(), list.over.count), (MAX_POINTS, 5));
    assert!(list.over.text().starts_with("lines 1000007, 1000008,"));
    let start = std::time::Instant::now();
    assert_eq!(origin(&list, &holes()), Origin::Other);
    assert!(start.elapsed() < std::time::Duration::from_secs(30));
}

/// A board with one square of copper of 2 mm on layer 2, in this net.
fn square(at: Point, net: Option<&str>) -> Board {
    Board {
        copper: vec![CopperItem::Region {
            layer: 1,
            contour: shape::rectangle(at, 2.0, 2.0),
            holes: Vec::new(),
            net: net.map(str::to_string),
        }],
        ..Board::default()
    }
}

/// Where the points of a list lie on the copper of such a board.
fn on(board: &Board, list: &Netlist) -> Matched {
    let islands = [vec![0]];
    let index = BTreeMap::from([(1, 0), (2, 1)]);
    let copper = Copper {
        board,
        islands: &islands,
        index: &index,
        count: 2,
    };
    copper.matched(list)
}

#[test]
fn a_list_without_holes_is_used_only_where_it_lies_on_the_copper() {
    let list = list(&[R2]);
    let fitted = Fitted::new("made-up.d356", &list, &holes()).unwrap();
    // R2.1 is at (19.31, 19.60).
    let there = on(&square(shape::pt(19.0, 19.0), None), &fitted.list);
    assert!(!fitted.is_elsewhere(&there));
    assert_eq!(there.areas, [Some(0)]);
    assert_eq!(there.names[&0].as_deref(), Some("SIG"));
    let off = on(&square(shape::pt(40.0, 19.0), None), &fitted.list);
    assert!(fitted.is_elsewhere(&off));
    assert!(off.names.is_empty() && off.bare.count == 1);
    // Holes that agree have shown the origin already.
    let first = J1.replace("-2", "-1").replace("X+012811", "X+011811");
    let drilled = super::read(format!("{HEAD}{VIA}\n{first}\n{J1}\n{H1}\n999\n").as_bytes());
    let drilled = drilled.unwrap();
    let fitted = Fitted::new("made-up.d356", &drilled, &holes()).unwrap();
    assert!(!fitted.is_elsewhere(&on(&Board::default(), &fitted.list)));
}

#[test]
fn a_point_on_plain_copper_is_compared_with_the_stated_net() {
    let list = list(&[R2]);
    let fitted = Fitted::new("made-up.d356", &list, &[]).unwrap();
    for (stated, differs) in [("Sig", false), ("GND", true)] {
        let mut board = square(shape::pt(19.0, 19.0), Some(stated));
        let matched = on(&board, &fitted.list);
        let mut notes = Notes::default();
        fill_stated(&mut board.copper, &[vec![0]], &fitted, &matched, &mut notes);
        let said = notes
            .list()
            .iter()
            .any(|n| n.message.contains("1 test point(s) name another net"));
        assert_eq!(said, differs, "{stated}");
        assert_eq!(board.copper[0].net(), Some(stated));
    }
}

#[test]
fn small_letters_that_the_file_lost_are_a_note() {
    let named = "P  NNAMEM0000 Sensor_Output_Filtered";
    let long = R2.replace("SIG  ", "M0000");
    let list = list(&[named, R2, &long, &R2.replace("SIG", "123")]);
    let fitted = Fitted::new("made-up.d356", &list, &[]).unwrap();
    let mut found = Notes::default();
    notes(&fitted, &Matched::default(), &mut found);
    let count = |text: &str| {
        found
            .list()
            .iter()
            .filter(|n| n.message.contains(text))
            .count()
    };
    // Of SIG, 123, and the long name only SIG can have lost any.
    assert_eq!(count("1 net name(s) of made-up.d356 are in capitals"), 1);
}
