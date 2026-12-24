//! Flex and rigid-flex boards: the board regions, their layer stacks and their bending lines
//! (#166). The board is still read as one flat rigid board; this only picks the stack its
//! thickness comes from and says, in a note, what the flat board leaves out.
//!
//! Worked out from our own CC0 test boards `rigid-flex` and `flex` (their numbers are in
//! tests/boards/README.txt) and from `empty-outline` for a plain board:
//!
//! - `/Board6/Data` names each sub-stack: `V9_SUBSTACKn_ID` (a `{GUID}`), `V9_SUBSTACKn_NAME`
//!   and `V9_SUBSTACKn_ISFLEX`. Every board saved by Altium 26.12.2 has sub-stack 0 ("Board
//!   Layer Stack"); `rigid-flex` also has sub-stack 1 ("Flex"). For each stack layer n and
//!   sub-stack id, `V9_STACK_LAYERn_{id}CONTEXT=1` leaves the layer out of that sub-stack (see
//!   `board::left_out`).
//! - `/BoardRegions/Data` is a run of records framed like those of `/Regions6/Data` (see
//!   `board.rs`): a type byte `0x0b`, a `u32` length, 18 bytes, a `u32` text length, the text,
//!   a `u32` vertex count and that many `f64` (x, y) pairs in 1/10000 mil, the region's outline.
//!   The text holds `NAME`, `LAYERSTACKID` (the sub-stack's id), `LOCKED3D` (TRUE or FALSE),
//!   `BENDINGLINECOUNT` and `BENDINGLINE0`, `BENDINGLINE1`, ….
//!   `empty-outline` has one region ("Layer Stack Region 1"), the whole board, with no bending
//!   line.
//! - A bending line is seven numbers separated by `;`: the angle in degrees (`9E1` for 90), the
//!   radius in 1/10000 mil, a third number we do not know (0 on both boards), then x1, y1, x2,
//!   y2 in 1/10000 mil. These four are measured from the lower-left corner of the region's
//!   outline (its smallest x and y), not from the board origin: on `rigid-flex` the line drawn
//!   at x 25 across the Flex Region (x 15 to 35) is stored at x 10, and on `flex` (one region,
//!   the whole board) at x 25. Both regions are rectangles, so whether it is the corner of the
//!   outline's bounding box or a vertex of the outline is not known.
//! - Whether a fold is shown folded or flat in Altium's 3D view is not stored: the two files
//!   saved folded and unfolded differ only in the saved 3D view.

use std::collections::BTreeMap;

use board_model::{Note, Point, Severity};

use crate::board::{
    read_u32, region_points, unit_to_mm, Properties, MAX_STACK_LAYERS, REGION_RECORD,
    REGION_SKIPPED,
};

/// The most board regions read from one stream.
const MAX_BOARD_REGIONS: usize = 10_000;
/// The most bending lines read from one region.
const MAX_BENDING_LINES: usize = 10_000;
/// The most regions the note on a flat board names; the rest are counted.
const MAX_NAMED_REGIONS: usize = 20;
/// Bending angles beyond this many degrees (either way) are not real.
const MAX_BEND_DEG: f64 = 360.0;

/// One sub-stack of the layer stack (`V9_SUBSTACKn_…` in `/Board6/Data`).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SubStack {
    pub id: String,
    pub name: String,
    pub flex: bool,
}

/// The sub-stacks in their order in the file.
pub(crate) fn sub_stacks(board: &Properties) -> Vec<SubStack> {
    let mut stacks = Vec::new();
    for n in 0..MAX_STACK_LAYERS {
        let Some(id) = board.get(&format!("V9_SUBSTACK{n}_ID")) else {
            break;
        };
        stacks.push(SubStack {
            id: id.trim().to_string(),
            name: board
                .get(&format!("V9_SUBSTACK{n}_NAME"))
                .unwrap_or_default()
                .trim()
                .to_string(),
            flex: board.get(&format!("V9_SUBSTACK{n}_ISFLEX")) == Some("TRUE"),
        });
    }
    stacks
}

/// A bending line of a board region, in board coordinates (mm).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BendLine {
    pub angle_deg: f64,
    pub radius: f64,
    pub from: Point,
    pub to: Point,
}

/// One record of `/BoardRegions/Data`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BoardRegion {
    pub name: String,
    /// The `LAYERSTACKID`: the id of the sub-stack the region is made of.
    pub stack: Option<String>,
    pub locked_3d: bool,
    pub bends: Vec<BendLine>,
    /// Bending lines the record counts but that could not be read.
    pub bad_bends: usize,
}

/// A `BENDINGLINEn` value: angle, radius, an unknown number, x1, y1, x2, y2. The points are
/// measured from the region's lower-left corner; `None` when it is not seven numbers in range.
pub(crate) fn bend_line(value: &str) -> Option<(f64, f64, Point, Point)> {
    let fields: Vec<&str> = value.split(';').map(str::trim).collect();
    let [angle, radius, _unknown, x1, y1, x2, y2] = fields.as_slice() else {
        return None;
    };
    let number = |s: &str| s.parse::<f64>().ok().filter(|v| v.is_finite());
    let angle = number(angle).filter(|a| a.abs() <= MAX_BEND_DEG)?;
    let radius = unit_to_mm(number(radius)?).ok().filter(|r| *r >= 0.0)?;
    let mm = |s: &str| unit_to_mm(number(s)?).ok();
    let from = Point {
        x: mm(x1)?,
        y: mm(y1)?,
    };
    let to = Point {
        x: mm(x2)?,
        y: mm(y2)?,
    };
    Some((angle, radius, from, to))
}

/// Reads `/BoardRegions/Data`. Nothing here stops the board from being read: a record that
/// cannot be read is left out and counted in a Dropped note.
pub(crate) fn read(data: &[u8], notes: &mut Vec<Note>) -> Vec<BoardRegion> {
    let mut regions = Vec::new();
    let mut unreadable = 0usize;
    let mut at = 0usize;
    while at < data.len() {
        if regions.len() + unreadable >= MAX_BOARD_REGIONS {
            notes.push(Note {
                severity: Severity::Dropped,
                message: format!(
                    "/BoardRegions/Data has more than {MAX_BOARD_REGIONS} records; the rest \
                     were not read"
                ),
            });
            break;
        }
        let Some(body) = record_body(data, at) else {
            unreadable += 1;
            break;
        };
        at = at.saturating_add(5).saturating_add(body.len());
        match region(body) {
            Some(r) => regions.push(r),
            None => unreadable += 1,
        }
    }
    if unreadable > 0 {
        notes.push(Note {
            severity: Severity::Dropped,
            message: format!(
                "/BoardRegions/Data: {unreadable} board region record(s) could not be read"
            ),
        });
    }
    regions
}

/// The body of the record at `at`, if its type and length are right.
fn record_body(data: &[u8], at: usize) -> Option<&[u8]> {
    if data.get(at).copied()? != REGION_RECORD {
        return None;
    }
    let len = read_u32(data, at.checked_add(1)?)?;
    let start = at.checked_add(5)?;
    data.get(start..start.checked_add(len)?)
}

/// One region from its record body.
fn region(body: &[u8]) -> Option<BoardRegion> {
    let text_len = read_u32(body, REGION_SKIPPED)?;
    let text_start = REGION_SKIPPED + 4;
    let text_end = text_start.checked_add(text_len)?;
    let props = Properties::parse(body.get(text_start..text_end)?);
    let corners = region_points(body, text_end).ok()?;
    let corner = Point {
        x: corners.iter().map(|p| p.x).fold(f64::INFINITY, f64::min),
        y: corners.iter().map(|p| p.y).fold(f64::INFINITY, f64::min),
    };
    let count = props
        .get("BENDINGLINECOUNT")
        .and_then(|v| v.trim().parse::<usize>().ok())
        .unwrap_or(0);
    // The lines the record holds, not the numbers up to its count: a short record can give any
    // count.
    let limit = count.min(MAX_BENDING_LINES);
    let mut lines: Vec<(usize, &str)> = props
        .fields()
        .iter()
        .filter_map(|(key, value)| {
            let digits = key.strip_prefix("BENDINGLINE")?;
            let n = digits.parse::<usize>().ok().filter(|n| *n < limit)?;
            // Only the number as the file writes it: no sign and no leading zeros.
            let plain = digits == "0" || !digits.starts_with(['0', '+']);
            plain.then_some((n, value.as_str()))
        })
        .collect();
    lines.sort_by_key(|(n, _)| *n);
    let bends: Vec<BendLine> = lines
        .iter()
        .filter_map(|(_, value)| bend_line(value))
        .map(|(angle_deg, radius, from, to)| BendLine {
            angle_deg,
            radius,
            from: Point {
                x: corner.x + from.x,
                y: corner.y + from.y,
            },
            to: Point {
                x: corner.x + to.x,
                y: corner.y + to.y,
            },
        })
        .collect();
    let bad_bends = count.saturating_sub(bends.len());
    Some(BoardRegion {
        name: props.get("NAME").unwrap_or_default().trim().to_string(),
        stack: props.get("LAYERSTACKID").map(|v| v.trim().to_string()),
        locked_3d: props.get("LOCKED3D") == Some("TRUE"),
        bends,
        bad_bends,
    })
}

/// The sub-stacks by their ids; the first of a repeated id wins.
fn by_id(stacks: &[SubStack]) -> BTreeMap<&str, &SubStack> {
    let mut map = BTreeMap::new();
    for s in stacks {
        map.entry(s.id.as_str()).or_insert(s);
    }
    map
}

/// The sub-stack the board is read with: that of the first region locked in 3D (the one that
/// stays put when Altium folds the board), else sub-stack 0. `None` when the file names none.
pub(crate) fn chosen<'a>(stacks: &'a [SubStack], regions: &[BoardRegion]) -> Option<&'a SubStack> {
    let ids = by_id(stacks);
    regions
        .iter()
        .filter(|r| r.locked_3d)
        .find_map(|r| ids.get(r.stack.as_deref()?).copied())
        .or_else(|| stacks.first())
}

/// A Warning note for a board with more than one region, a flexible stack or a bending line,
/// which is read as one flat rigid board at the thickness of `chosen`; nothing for a plain board.
pub(crate) fn note(
    board: &Properties,
    stacks: &[SubStack],
    regions: &[BoardRegion],
    chosen: Option<&SubStack>,
    notes: &mut Vec<Note>,
) {
    let ids = by_id(stacks);
    let used = |r: &BoardRegion| ids.get(r.stack.as_deref()?).copied();
    let flexible =
        regions.iter().any(|r| used(r).is_some_and(|s| s.flex)) || chosen.is_some_and(|s| s.flex);
    let bent = regions
        .iter()
        .any(|r| !r.bends.is_empty() || r.bad_bends > 0);
    if regions.len() <= 1 && !flexible && !bent {
        return;
    }
    let thickness = |s: &SubStack| {
        crate::board::stack_thickness(board, Some(&s.id))
            .ok()
            .map_or_else(|| "thickness unknown".to_string(), |(_, t)| mm(t))
    };
    let head = match chosen {
        Some(s) => format!(
            "the board is read as one flat rigid board at {}'s thickness {}",
            s.name,
            thickness(s)
        ),
        None => "the board is read as one flat rigid board".to_string(),
    };
    let mut listed: Vec<String> = regions
        .iter()
        .take(MAX_NAMED_REGIONS)
        .map(|r| {
            let mut parts = vec![match used(r) {
                Some(s) if s.flex => format!("{} (flexible), {}", s.name, thickness(s)),
                Some(s) => format!("{}, {}", s.name, thickness(s)),
                None => "a layer stack the file does not name".to_string(),
            }];
            if r.locked_3d {
                parts.push("locked in 3D".into());
            }
            let total = r.bends.len() + r.bad_bends;
            if total > 0 {
                let mut bends = format!("{total} bend line{}", if total == 1 { "" } else { "s" });
                let shown: Vec<String> = r
                    .bends
                    .iter()
                    .map(|b| format!("{}°, r {}", number(b.angle_deg), mm(b.radius)))
                    .collect();
                if !shown.is_empty() {
                    bends.push_str(&format!(" ({})", shown.join("; ")));
                }
                if r.bad_bends > 0 {
                    bends.push_str(&format!(", {} unreadable", r.bad_bends));
                }
                parts.push(bends);
            }
            format!("{}: {}", r.name, parts.join(", "))
        })
        .collect();
    if regions.len() > MAX_NAMED_REGIONS {
        listed.push(format!("{} more", regions.len() - MAX_NAMED_REGIONS));
    }
    notes.push(Note {
        severity: Severity::Warning,
        message: format!(
            "{head}{}; regions: {}",
            if bent { ", with no bend folded" } else { "" },
            listed.join("; ")
        ),
    });
}

/// A number with at most three decimals and no trailing zeros, e.g. `0.19` or `4`.
fn number(v: f64) -> String {
    let text = format!("{v:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".into()
    } else {
        text.into()
    }
}

/// A length in mm as [`number`] writes it, with its unit.
fn mm(v: f64) -> String {
    format!("{} mm", number(v))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(text: &str, corners: &[(f64, f64)]) -> Vec<u8> {
        let mut body = vec![0u8; REGION_SKIPPED];
        let mut text = text.as_bytes().to_vec();
        text.push(0);
        body.extend_from_slice(&(text.len() as u32).to_le_bytes());
        body.extend_from_slice(&text);
        body.extend_from_slice(&(corners.len() as u32).to_le_bytes());
        for (x, y) in corners {
            body.extend_from_slice(&x.to_le_bytes());
            body.extend_from_slice(&y.to_le_bytes());
        }
        let mut bytes = vec![REGION_RECORD];
        bytes.extend_from_slice(&(body.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&body);
        bytes
    }

    /// 1 mm in 1/10000 mil.
    const MM: f64 = 10_000.0 / 0.0254;

    #[test]
    fn bending_lines_parse_from_the_rigid_flex_board() {
        let (angle, radius, from, to) =
            bend_line("9E1;1574804;0;3937012;0;3937012;11811034").unwrap();
        assert_eq!(angle, 90.0);
        assert!((radius - 4.0).abs() < 0.001, "{radius}");
        assert!(
            (from.x - 10.0).abs() < 0.001 && from.y.abs() < 0.001,
            "{from:?}"
        );
        assert!(
            (to.x - 10.0).abs() < 0.001 && (to.y - 30.0).abs() < 0.001,
            "{to:?}"
        );
        let (angle, radius, ..) = bend_line("9E1;100000;0;9842525;11811034;9842525;5").unwrap();
        assert_eq!(angle, 90.0);
        assert!((radius - 0.254).abs() < 0.001, "{radius}");
    }

    #[test]
    fn malformed_bending_lines_are_refused() {
        for bad in [
            "",
            "9E1",
            "9E1;1;0;0;0;0",
            "9E1;1;0;0;0;0;0;0",
            "x;1;0;0;0;0;0",
            "NaN;1;0;0;0;0;0",
            "9E1;-5;0;0;0;0;0",
            "9E9;1;0;0;0;0;0",
            "9E1;1;0;1E300;0;0;0",
            "9E1;1;0;inf;0;0;0",
        ] {
            assert_eq!(bend_line(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn bend_lines_are_moved_to_the_region_corner() {
        let data = record(
            "|NAME=Flex|LOCKED3D=FALSE|LAYERSTACKID={B}|BENDINGLINECOUNT=1\
             |BENDINGLINE0=9E1;1574804;0;3937012;0;3937012;11811034",
            &[
                (35.0 * MM, 0.0),
                (15.0 * MM, 0.0),
                (15.0 * MM, 30.0 * MM),
                (35.0 * MM, 30.0 * MM),
            ],
        );
        let mut notes = Vec::new();
        let regions = read(&data, &mut notes);
        assert!(notes.is_empty(), "{notes:?}");
        let b = &regions[0].bends[0];
        assert!(
            (b.from.x - 25.0).abs() < 0.001 && (b.to.x - 25.0).abs() < 0.001,
            "{b:?}"
        );
        assert_eq!(regions[0].stack.as_deref(), Some("{B}"));
    }

    #[test]
    fn hostile_board_regions_are_notes_not_panics() {
        let good = record(
            "|NAME=A|BENDINGLINECOUNT=3|BENDINGLINE0=9E1;1;0;0;0;0;0|BENDINGLINE1=junk",
            &[(0.0, 0.0), (1.0, 0.0), (1.0, 1.0)],
        );
        let mut notes = Vec::new();
        let regions = read(&good, &mut notes);
        assert_eq!(regions[0].bends.len(), 1);
        assert_eq!(regions[0].bad_bends, 2);
        let huge = record(
            "|NAME=A|BENDINGLINECOUNT=4294967295",
            &[(0.0, 0.0), (1.0, 0.0), (1.0, 1.0)],
        );
        let regions = read(&huge, &mut notes);
        assert_eq!(regions[0].bends.len(), 0);
        let mut cases: Vec<Vec<u8>> = vec![
            vec![],
            vec![0x0b],
            vec![0x0c, 1, 0, 0, 0, 0],
            vec![0x0b, 0xff, 0xff, 0xff, 0xff],
            record("|NAME=A", &[(0.0, 0.0)]),
            record("|NAME=A", &[(f64::NAN, 0.0), (1.0, 0.0), (1.0, 1.0)]),
        ];
        for n in 0..good.len() {
            cases.push(good[..n].to_vec());
        }
        let mut tail = good.clone();
        tail.extend_from_slice(&[0x0b, 1, 0, 0]);
        cases.push(tail);
        for data in cases {
            let mut notes = Vec::new();
            let _ = read(&data, &mut notes);
        }
    }

    #[test]
    fn numbers_drop_trailing_zeros() {
        assert_eq!(number(0.19), "0.19");
        assert_eq!(number(4.000_002), "4");
        assert_eq!(number(1.6), "1.6");
        assert_eq!(number(-0.0001), "0");
        assert_eq!(mm(0.254), "0.254 mm");
    }

    /// Lines are read in the order of their numbers, and the rest of the count is unreadable. Only
    /// the lines the record holds are looked at.
    #[test]
    fn a_large_bending_line_count_is_counted_not_walked() {
        let line = |angle: u32| format!("{angle};1574804;0;3937012;0;3937012;11811034");
        let text = format!(
            "NAME=A|BENDINGLINECOUNT=1000000|BENDINGLINE10={}|BENDINGLINE2={}|BENDINGLINE02={}\
             |BENDINGLINE20000={}",
            line(10),
            line(20),
            line(30),
            line(40)
        );
        let data = record(&text, &[(0.0, 0.0), (MM, 0.0), (MM, MM)]);
        let regions = read(&data, &mut Vec::new());
        assert_eq!(regions.len(), 1);
        let angles: Vec<f64> = regions[0].bends.iter().map(|b| b.angle_deg).collect();
        assert_eq!(angles, [20.0, 10.0]);
        assert_eq!(regions[0].bad_bends, 999_998);
    }

    #[test]
    fn the_flat_board_note_names_twenty_regions_and_counts_the_rest() {
        let region = |n: usize| BoardRegion {
            name: format!("Region {n}"),
            stack: Some("{A}".into()),
            locked_3d: false,
            bends: Vec::new(),
            bad_bends: 0,
        };
        let stack = |name: &str| SubStack {
            id: "{A}".into(),
            name: name.into(),
            flex: false,
        };
        // The first of two stacks with one id is the one used.
        let stacks = [stack("First"), stack("Second")];
        let regions: Vec<BoardRegion> = (1..=25).map(region).collect();
        let mut notes = Vec::new();
        note(
            &Properties::default(),
            &stacks,
            &regions,
            chosen(&stacks, &regions),
            &mut notes,
        );
        let message = &notes[0].message;
        assert!(message.contains("Region 20: First, 0 mm"), "{message}");
        assert!(message.ends_with("; 5 more"), "{message}");
        assert!(!message.contains("Region 21") && !message.contains("Second"));
    }
}
