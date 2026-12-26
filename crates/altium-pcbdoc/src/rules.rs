//! Design rules: what `/Rules6/Data` says about the whole board, and what it says about some
//! objects only.
//!
//! Worked out from our own CC0 test boards (see LEGAL.md) and the numbers in their README.txt;
//! `docs/altium-design-rules.md` lists the evidence for each field. A record (see `planes.rs` for
//! its frame) is text: `RULEKIND`, `NAME`, `ENABLED`, `PRIORITY`, `SCOPE1EXPRESSION`,
//! `SCOPE2EXPRESSION`, and the fields of its kind. The kinds whose values we read are:
//!
//! - `RULEKIND=Width` with `MINLIMIT`, `PREFEREDWIDTH` (Altium's spelling), and `MAXLIMIT`:
//!   0.150, 0.200, and 0.500 on `dense-board`, set for both copper layers. That board also
//!   stores 10mil for thirty layers it does not have, as `MIDLAYERn_MINWIDTH` and so on, and
//!   nothing for the two it has. So a layer has the main values unless the rule gives it one of
//!   its own, and we read each main value that no layer of the board replaces. Openly licensed
//!   boards with such fields and inner layers agree: their narrowest track is as wide as `MINLIMIT`.
//!   `MIDLAYERn` is Mid Layer n, layer byte n + 1 (see `copper.rs`).
//! - `RULEKIND=HoleSize` with `MINLIMIT` and `MAXLIMIT`: `dense-board` allows holes up to 3.500.
//!   No README states a smallest hole. We read `MINLIMIT` as the other end of the same range,
//!   because no board of ours, and no openly licensed one we looked at, has a smaller hole.
//! - `RULEKIND=Clearance` with `GAP` and `GENERICCLEARANCE`, both 0.254 on `dense-board`. No
//!   board tells the two apart, so a rule where they differ is not read. Nor is one with a table
//!   in `OBJECTCLEARANCES`, or for anything but different nets on the same layer. The smaller of
//!   the two numbers is still handed over as the rule's least clearance, unless the rule exempts
//!   the pads of one footprint.
//! - `RULEKIND=HoleToHoleClearance` with `GAP`, from hole edge to hole edge: 10mil on our boards,
//!   and the smallest gap of nearly every openly licensed board we measured is that or more.
//! - `RULEKIND=MinimumAnnularRing` with `MINIMUMRING`, from hole edge to copper edge. No board of
//!   ours has it; on openly licensed boards the smallest ring is that or more.
//! - `RULEKIND=BoardOutlineClearance` with `GAP` and `GENERICCLEARANCE`, from copper to the board's
//!   edge. No board of ours has it; openly licensed boards keep it. It is not read when the two
//!   differ, or when `OBJECTCLEARANCES` asks for less at an edge for some kind of object.
//!
//! Every other kind, scope, and value keeps its record as written, and [`DesignRule::constraint`]
//! or [`DesignRule::board_wide`] says that it was not read. We add no note here: the rules are
//! handed over whole, and whoever converts them says what the target cannot hold.

use board_model::{DesignRule, LeastClearance, RuleConstraint, RuleTarget};
use std::collections::BTreeSet;

use crate::board::Properties;
use crate::planes::rule_records;

/// Lengths closer than this, in mm, are the same: the file keeps four decimals of a mil.
const SAME_LENGTH: f64 = 1e-6;

/// A ten thousandth of a mil in mm.
const MM_PER_UNIT: f64 = 0.00000254;

/// The numbers of Altium's mid layers.
const MID_LAYERS: std::ops::RangeInclusive<u8> = 1..=30;

/// Reads every rule of `/Rules6/Data`, in the file's order. `mid_layers` holds the numbers of the
/// mid layers the board has. A value that cannot be read leaves its rule without a constraint;
/// only a broken record frame is an error.
pub(crate) fn read(
    data: Option<&[u8]>,
    mid_layers: &BTreeSet<u8>,
) -> Result<Vec<DesignRule>, String> {
    let records = match data {
        Some(data) => rule_records(data)?,
        None => Vec::new(),
    };
    Ok(records
        .into_iter()
        .map(|record| rule(record, mid_layers))
        .collect())
}

fn rule(record: Properties, mid_layers: &BTreeSet<u8>) -> DesignRule {
    let text = |key: &str| record.get(key).unwrap_or_default().trim().to_string();
    let scopes: Vec<String> = ["SCOPE1EXPRESSION", "SCOPE2EXPRESSION"]
        .into_iter()
        .filter_map(|key| record.get(key))
        .map(|scope| scope.trim().to_string())
        .collect();
    let kind = text("RULEKIND");
    let constraint = match kind.as_str() {
        "Width" => width(&record, mid_layers),
        "Clearance" => clearance(&record),
        "HoleSize" => hole_size(&record),
        "HoleToHoleClearance" => hole_to_hole(&record),
        "MinimumAnnularRing" => {
            length(&record, "MINIMUMRING").map(|min| RuleConstraint::AnnularRing { min })
        }
        "BoardOutlineClearance" => edge_clearance(&record),
        _ => None,
    };
    let least_clearance = (kind == "Clearance")
        .then(|| least_clearance(&record))
        .flatten();
    DesignRule {
        least_clearance,
        name: text("NAME"),
        // Both scopes must be there and say so: a missing one is unknown, not every object.
        board_wide: scopes.len() == 2 && scopes.iter().all(|s| s == "All"),
        target: target(&scopes),
        enabled: text("ENABLED") == "TRUE",
        // Altium's lowest number wins (`plane-polygon-connect`); here the highest does.
        priority: text("PRIORITY")
            .parse::<i32>()
            .ok()
            .and_then(i32::checked_neg),
        kind,
        scopes,
        constraint,
        fields: record.into_fields(),
    }
}

/// The net or net class of a first scope that is exactly `InNet('name')` or `InNetClass('name')`,
/// beside a second scope of `All`. A scope joined with `And`, `Or`, or `Not` is neither.
fn target(scopes: &[String]) -> Option<RuleTarget> {
    let [first, second] = scopes else {
        return None;
    };
    if second != "All" {
        return None;
    }
    let name = |start: &str| {
        first
            .strip_prefix(start)?
            .strip_suffix("')")
            .filter(|name| !name.is_empty() && !name.contains('\''))
            .map(str::to_string)
    };
    name("InNet('")
        .map(RuleTarget::Net)
        .or_else(|| name("InNetClass('").map(RuleTarget::NetClass))
}

/// A length of zero or more, when the field holds one.
fn length(record: &Properties, key: &str) -> Option<f64> {
    record.length_mm(key).ok().flatten().filter(|&mm| mm >= 0.0)
}

fn says(record: &Properties, key: &str, value: &str) -> bool {
    record.get(key).map(str::trim) == Some(value)
}

/// Whether the rule gives a layer the board has a value of its own, in a field that ends in `end`.
/// A layer we cannot place counts as one the board has.
fn has_own_value(record: &Properties, end: &str, mid_layers: &BTreeSet<u8>) -> bool {
    record.fields().keys().any(|key| {
        key.strip_suffix(end).is_some_and(|layer| {
            crate::layer_name::normalized(layer)
                .strip_prefix("MIDLAYER")
                .and_then(|number| number.parse::<u8>().ok())
                .filter(|number| MID_LAYERS.contains(number))
                .is_none_or(|number| mid_layers.contains(&number))
        })
    })
}

fn width(record: &Properties, mid_layers: &BTreeSet<u8>) -> Option<RuleConstraint> {
    if !says(record, "NETSCOPE", "AnyNet") || !says(record, "LAYERKIND", "SameLayer") {
        return None;
    }
    let min = length(record, "MINLIMIT")?;
    let preferred = length(record, "PREFEREDWIDTH")?;
    let max = length(record, "MAXLIMIT")?;
    if min > preferred || preferred > max {
        return None;
    }
    // A value that some layer replaces does not hold for the whole board.
    let shared = |end, value| (!has_own_value(record, end, mid_layers)).then_some(value);
    let (min, preferred, max) = (
        shared("_MINWIDTH", min),
        shared("_PREFWIDTH", preferred),
        shared("_MAXWIDTH", max),
    );
    (min.is_some() || preferred.is_some() || max.is_some()).then_some(RuleConstraint::TrackWidth {
        min,
        preferred,
        max,
    })
}

/// The sizes a hole may have. Every board says `ABSOLUTEVALUES=TRUE`, beside two percentages that
/// no README explains, so a rule that says otherwise is not read.
fn hole_size(record: &Properties) -> Option<RuleConstraint> {
    let as_seen = says(record, "NETSCOPE", "AnyNet")
        && says(record, "LAYERKIND", "SameLayer")
        && says(record, "ABSOLUTEVALUES", "TRUE");
    if !as_seen {
        return None;
    }
    let min = length(record, "MINLIMIT")?;
    let max = length(record, "MAXLIMIT")?;
    (min <= max).then_some(RuleConstraint::HoleSize { min, max })
}

fn hole_to_hole(record: &Properties) -> Option<RuleConstraint> {
    if !says(record, "NETSCOPE", "AnyNet") || !says(record, "LAYERKIND", "SameLayer") {
        return None;
    }
    let min = length(record, "GAP")?;
    Some(RuleConstraint::HoleToHole { min })
}

/// The distance from copper to the board's edge. `OBJECTCLEARANCES` lists pairs of object kinds
/// with a distance of their own, as whole numbers of a ten thousandth of a mil. A pair with an
/// edge that asks for less than `GAP` is an exception that one number cannot hold.
fn edge_clearance(record: &Properties) -> Option<RuleConstraint> {
    let as_seen = (says(record, "NETSCOPE", "DifferentNets") || says(record, "NETSCOPE", "AnyNet"))
        && says(record, "LAYERKIND", "SameLayer")
        && says(record, "IGNOREPADTOPADCLEARANCEINFOOTPRINT", "FALSE");
    if !as_seen {
        return None;
    }
    let min = length(record, "GAP")?;
    let generic = length(record, "GENERICCLEARANCE")?;
    if (min - generic).abs() > SAME_LENGTH {
        return None;
    }
    let table = record.get("OBJECTCLEARANCES")?.trim();
    let held = table
        .split(';')
        .filter(|entry| !entry.is_empty())
        .all(|entry| {
            let Some((pair, value)) = entry.rsplit_once(':') else {
                return false;
            };
            // Every file we have names the edge second; an entry the other way round counts too.
            !pair.contains("Edge")
                || value
                    .parse::<u32>()
                    .is_ok_and(|value| f64::from(value) * MM_PER_UNIT >= min - SAME_LENGTH)
        });
    held.then_some(RuleConstraint::EdgeClearance { min })
}

fn clearance(record: &Properties) -> Option<RuleConstraint> {
    let as_seen = says(record, "NETSCOPE", "DifferentNets")
        && says(record, "LAYERKIND", "SameLayer")
        && says(record, "IGNOREPADTOPADCLEARANCEINFOOTPRINT", "FALSE")
        && says(record, "OBJECTCLEARANCES", "");
    if !as_seen {
        return None;
    }
    let min = length(record, "GAP")?;
    let generic = length(record, "GENERICCLEARANCE")?;
    ((min - generic).abs() <= SAME_LENGTH).then_some(RuleConstraint::Clearance { min })
}

/// The general clearance between different nets on one layer, for the pairs the rule takes.
/// `None` for a rule about pairs of one net. A table in `OBJECTCLEARANCES` is not read.
fn least_clearance(record: &Properties) -> Option<LeastClearance> {
    if says(record, "NETSCOPE", "SameNetOnly") {
        return None;
    }
    let pairs = (says(record, "NETSCOPE", "DifferentNets") || says(record, "NETSCOPE", "AnyNet"))
        && says(record, "LAYERKIND", "SameLayer")
        && !says(record, "IGNOREPADTOPADCLEARANCEINFOOTPRINT", "TRUE");
    let stated = match (length(record, "GAP"), length(record, "GENERICCLEARANCE")) {
        (Some(gap), Some(generic)) => Some(gap.min(generic)),
        (gap, _) => gap,
    };
    Some(match stated.filter(|&mm| pairs && mm > 0.0) {
        Some(mm) => LeastClearance::Stated(mm),
        None => LeastClearance::Unknown,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDTH: &str = "|RULEKIND=Width|NETSCOPE=AnyNet|LAYERKIND=SameLayer\
        |SCOPE1EXPRESSION=All|SCOPE2EXPRESSION=All|NAME=Width|ENABLED=TRUE|PRIORITY=1\
        |MAXLIMIT=19.685mil|MINLIMIT=5.9055mil|PREFEREDWIDTH=7.874mil";
    const CLEARANCE: &str = "|RULEKIND=Clearance|NETSCOPE=DifferentNets|LAYERKIND=SameLayer\
        |SCOPE1EXPRESSION=All|SCOPE2EXPRESSION=All|NAME=Clearance|ENABLED=TRUE|PRIORITY=1\
        |GAP=10mil|GENERICCLEARANCE=10mil|IGNOREPADTOPADCLEARANCEINFOOTPRINT=FALSE\
        |OBJECTCLEARANCES=";
    const HOLE_SIZE: &str = "|RULEKIND=HoleSize|NETSCOPE=AnyNet|LAYERKIND=SameLayer\
        |SCOPE1EXPRESSION=All|SCOPE2EXPRESSION=All|NAME=HoleSize|ENABLED=TRUE|PRIORITY=1\
        |ABSOLUTEVALUES=TRUE|MAXLIMIT=137.7953mil|MINLIMIT=1mil\
        |MAXPERCENT=80.000|MINPERCENT=20.000";

    const HOLE_TO_HOLE: &str = "|RULEKIND=HoleToHoleClearance|NETSCOPE=AnyNet\
        |LAYERKIND=SameLayer|SCOPE1EXPRESSION=All|SCOPE2EXPRESSION=All|NAME=HoleToHole\
        |ENABLED=TRUE|PRIORITY=1|GAP=10mil|ALLOWSTACKEDMICROVIAS=TRUE";
    const RING: &str = "|RULEKIND=MinimumAnnularRing|NETSCOPE=AnyNet|LAYERKIND=SameLayer\
        |SCOPE1EXPRESSION=All|SCOPE2EXPRESSION=All|NAME=Ring|ENABLED=TRUE|PRIORITY=1\
        |MINIMUMRING=7mil";
    const EDGE: &str = "|RULEKIND=BoardOutlineClearance|NETSCOPE=DifferentNets\
        |LAYERKIND=SameLayer|SCOPE1EXPRESSION=All|SCOPE2EXPRESSION=All|NAME=Edge|ENABLED=TRUE\
        |PRIORITY=1|GAP=10mil|GENERICCLEARANCE=10mil|IGNOREPADTOPADCLEARANCEINFOOTPRINT=FALSE\
        |OBJECTCLEARANCES=ClearanceObj_Poly-ClearanceObj_OutlineEdge:300000;\
        ClearanceObj_Via-ClearanceObj_SplitContinuation:0";

    #[test]
    fn distances_between_holes_ring_widths_and_edge_distances_are_read() {
        let value = |text: &str| match parsed(text).constraint {
            Some(RuleConstraint::HoleToHole { min }) => ("holes", min),
            Some(RuleConstraint::AnnularRing { min }) => ("ring", min),
            Some(RuleConstraint::EdgeClearance { min }) => ("edge", min),
            other => panic!("{other:?}"),
        };
        for (text, kind, want) in [
            (HOLE_TO_HOLE, "holes", 0.254),
            (RING, "ring", 0.1778),
            (EDGE, "edge", 0.254),
        ] {
            let (found, min) = value(text);
            assert_eq!(found, kind);
            assert!((min - want).abs() <= 0.001, "{kind} {min}");
            let off = parsed(&text.replace("ENABLED=TRUE", "ENABLED=FALSE"));
            assert!(!off.enabled);
            let second = parsed(&text.replace("PRIORITY=1", "PRIORITY=2"));
            assert!(second.priority < parsed(text).priority);
        }
        for (text, from, to) in [
            (HOLE_TO_HOLE, "|GAP=10mil", ""),
            (HOLE_TO_HOLE, "GAP=10mil", "GAP=-1mil"),
            (HOLE_TO_HOLE, "NETSCOPE=AnyNet", "NETSCOPE=DifferentNets"),
            (
                HOLE_TO_HOLE,
                "LAYERKIND=SameLayer",
                "LAYERKIND=AdjacentLayer",
            ),
            (RING, "MINIMUMRING=7mil", "MINIMUMRING=NaNmil"),
            (RING, "|MINIMUMRING=7mil", ""),
            (EDGE, "GAP=10mil", "GAP=8mil"),
            (EDGE, "OutlineEdge:300000", "OutlineEdge:0"),
            (EDGE, "OutlineEdge:300000", "CutoutEdge:99999"),
            (
                EDGE,
                "ClearanceObj_Poly-ClearanceObj_OutlineEdge:300000",
                "ClearanceObj_OutlineEdge-ClearanceObj_Poly:0",
            ),
            (
                EDGE,
                "OutlineEdge:300000",
                "OutlineEdge:99999999999999999999",
            ),
            (EDGE, "OutlineEdge:300000", "OutlineEdge"),
            (EDGE, "FOOTPRINT=FALSE", "FOOTPRINT=TRUE"),
        ] {
            let changed = text.replace(from, to);
            assert_ne!(changed, text, "{from}");
            assert_eq!(parsed(&changed).constraint, None, "{to}");
        }
        // A long table is read to its end: pairs without an edge never matter, and one edge
        // pair below the gap still counts when it is the last.
        let long = format!("{EDGE};{}", "a-b:300000;".repeat(100_000));
        assert!(matches!(
            parsed(&long).constraint,
            Some(RuleConstraint::EdgeClearance { .. })
        ));
        let low = format!("{long}ClearanceObj_Via-ClearanceObj_OutlineEdge:0");
        assert_eq!(parsed(&low).constraint, None);
    }

    /// The rule on a board with these mid layers.
    fn parsed_with(text: &str, mid_layers: &[u8]) -> DesignRule {
        let mid_layers = mid_layers.iter().copied().collect();
        rule(Properties::parse(text.as_bytes()), &mid_layers)
    }

    fn parsed(text: &str) -> DesignRule {
        parsed_with(text, &[])
    }

    /// Which of the smallest, preferred, and largest width were read.
    fn widths_read(rule: &DesignRule) -> [bool; 3] {
        match rule.constraint {
            Some(RuleConstraint::TrackWidth {
                min,
                preferred,
                max,
            }) => [min.is_some(), preferred.is_some(), max.is_some()],
            _ => [false; 3],
        }
    }

    #[test]
    fn values_no_board_shows_are_not_read() {
        assert_eq!(widths_read(&parsed_with(WIDTH, &[1, 2])), [true; 3]);
        assert!(parsed(CLEARANCE).constraint.is_some());
        assert!(parsed(HOLE_SIZE).constraint.is_some());
        for (from, to) in [
            ("MINLIMIT=5.9055mil", "MINLIMIT=0.15mm"),
            ("MINLIMIT=5.9055mil", "MINLIMIT=-1mil"),
            ("MINLIMIT=5.9055mil", "MINLIMIT=20mil"),
            ("PREFEREDWIDTH=7.874mil", "PREFEREDWIDTH=20mil"),
            ("MAXLIMIT=19.685mil", "MAXLIMIT=NaNmil"),
            ("|MAXLIMIT=19.685mil", ""),
            ("NETSCOPE=AnyNet", "NETSCOPE=SameNet"),
        ] {
            let text = WIDTH.replace(from, to);
            assert_ne!(text, WIDTH);
            assert_eq!(parsed(&text).constraint, None, "{to}");
        }
        for (from, to) in [
            ("GAP=10mil", "GAP=8mil"),
            ("GAP=10mil", "GAP="),
            ("|GENERICCLEARANCE=10mil", ""),
            ("OBJECTCLEARANCES=", "OBJECTCLEARANCES=1"),
            ("INFOOTPRINT=FALSE", "INFOOTPRINT=TRUE"),
            ("NETSCOPE=DifferentNets", "NETSCOPE=AnyNet"),
            ("LAYERKIND=SameLayer", "LAYERKIND=AdjacentLayer"),
        ] {
            let text = CLEARANCE.replace(from, to);
            assert_ne!(text, CLEARANCE);
            assert_eq!(parsed(&text).constraint, None, "{to}");
        }
        for (from, to) in [
            ("MINLIMIT=1mil", "MINLIMIT=200mil"),
            ("|MINLIMIT=1mil", ""),
            ("MAXLIMIT=137.7953mil", "MAXLIMIT=80%"),
            ("ABSOLUTEVALUES=TRUE", "ABSOLUTEVALUES=FALSE"),
            ("NETSCOPE=AnyNet", "NETSCOPE=DifferentNets"),
        ] {
            let text = HOLE_SIZE.replace(from, to);
            assert_ne!(text, HOLE_SIZE);
            assert_eq!(parsed(&text).constraint, None, "{to}");
        }
    }

    #[test]
    fn the_least_clearance_is_handed_over_beside_exceptions() {
        // 10mil is 0.254 mm and 8mil is 0.2032 mm.
        let least = |from: &str, to: &str| {
            let text = CLEARANCE.replace(from, to);
            assert_ne!(text, CLEARANCE, "{from}");
            parsed(&text).least_clearance
        };
        let stated = |found: Option<LeastClearance>, want: f64| {
            assert!(
                matches!(found, Some(LeastClearance::Stated(mm)) if (mm - want).abs() <= 0.001),
                "{found:?}"
            );
        };
        stated(parsed(CLEARANCE).least_clearance, 0.254);
        stated(least("GAP=10mil", "GAP=8mil"), 0.2032);
        stated(least("OBJECTCLEARANCES=", "OBJECTCLEARANCES=1"), 0.254);
        stated(
            least("|IGNOREPADTOPADCLEARANCEINFOOTPRINT=FALSE", ""),
            0.254,
        );
        stated(
            least("SCOPE2EXPRESSION=All", "SCOPE2EXPRESSION=InPoly"),
            0.254,
        );
        for (from, to) in [
            ("FOOTPRINT=FALSE", "FOOTPRINT=TRUE"),
            ("LAYERKIND=SameLayer", "LAYERKIND=AdjacentLayer"),
            ("NETSCOPE=DifferentNets", "NETSCOPE=Other"),
            ("|GAP=10mil", ""),
            ("GAP=10mil", "GAP=0mil"),
        ] {
            assert_eq!(least(from, to), Some(LeastClearance::Unknown), "{to}");
        }
        assert_eq!(least("DifferentNets", "SameNetOnly"), None);
        assert_eq!(parsed(WIDTH).least_clearance, None);
    }

    #[test]
    fn a_layer_with_its_own_width_counts_only_when_the_board_has_it() {
        for (field, mid_layers, read) in [
            ("MIDLAYER1_MINWIDTH", &[][..], [true; 3]),
            ("MIDLAYER3_MINWIDTH", &[1, 2][..], [true; 3]),
            ("mid layer3_MINWIDTH", &[1, 2][..], [true; 3]),
            ("MIDLAYER2_MINWIDTH", &[1, 2][..], [false, true, true]),
            ("mid layer2_MINWIDTH", &[1, 2][..], [false, true, true]),
            ("MIDLAYER1_MAXWIDTH", &[1, 2][..], [true, true, false]),
            ("TOPLAYER_PREFWIDTH", &[][..], [true, false, true]),
            ("BOTTOMLAYER_MINWIDTH", &[][..], [false, true, true]),
            // Layers we cannot place.
            ("MIDLAYER0_MINWIDTH", &[][..], [false, true, true]),
            ("MIDLAYER999_MINWIDTH", &[][..], [false, true, true]),
            ("OTHER_MINWIDTH", &[][..], [false, true, true]),
        ] {
            let rule = parsed_with(&format!("{WIDTH}|{field}=10mil"), mid_layers);
            assert_eq!(widths_read(&rule), read, "{field}");
        }
        let every = "|TOPLAYER_MINWIDTH=8mil|TOPLAYER_PREFWIDTH=8mil|TOPLAYER_MAXWIDTH=8mil";
        assert_eq!(parsed(&format!("{WIDTH}{every}")).constraint, None);
    }

    #[test]
    fn only_two_scopes_of_all_are_board_wide() {
        assert!(parsed(WIDTH).board_wide);
        for (from, to) in [
            ("SCOPE1EXPRESSION=All", "SCOPE1EXPRESSION=InNet('GND')"),
            ("SCOPE2EXPRESSION=All", "SCOPE2EXPRESSION=IsPad"),
            ("SCOPE1EXPRESSION=All", "SCOPE1EXPRESSION="),
            ("|SCOPE2EXPRESSION=All", ""),
        ] {
            let rule = parsed(&WIDTH.replace(from, to));
            assert!(!rule.board_wide, "{to}");
            assert_eq!(rule.name, "Width");
        }
        let rule = parsed(&WIDTH.replace("=All|SCOPE2", "=InNet('GND')|SCOPE2"));
        assert_eq!(rule.scopes, ["InNet('GND')", "All"]);
    }

    #[test]
    fn only_a_plain_net_or_class_scope_has_a_target() {
        let of = |first: &str, second: &str| {
            let text = WIDTH.replace(
                "SCOPE1EXPRESSION=All|SCOPE2EXPRESSION=All",
                &format!("SCOPE1EXPRESSION={first}|SCOPE2EXPRESSION={second}"),
            );
            parsed(&text).target
        };
        assert_eq!(
            of("InNet('GND')", "All"),
            Some(RuleTarget::Net("GND".into()))
        );
        assert_eq!(
            of("InNetClass('A (1) B')", "All"),
            Some(RuleTarget::NetClass("A (1) B".into()))
        );
        for scope in [
            "All",
            "InNet('')",
            "InNet('A') Or InNet('B')",
            "(InNet('A'))",
            "Not InNet('A')",
            "InNetClass('A') And OnLayer('Top Layer')",
            "InComponent('U1')",
            "InDifferentialPairClass('A')",
            "InNet('A",
            "InNet(",
        ] {
            assert_eq!(of(scope, "All"), None, "{scope}");
        }
        assert_eq!(of("All", "InNet('A')"), None);
        assert_eq!(of("InNet('A')", "InNet('B')"), None);
        let long = "InNet('A') Or ".repeat(100_000);
        assert_eq!(of(&long, "All"), None);
    }

    #[test]
    fn a_rule_is_on_only_when_the_file_says_so() {
        assert!(parsed(WIDTH).enabled);
        assert!(!parsed(&WIDTH.replace("ENABLED=TRUE", "ENABLED=FALSE")).enabled);
        assert!(!parsed(&WIDTH.replace("|ENABLED=TRUE", "")).enabled);
    }

    #[test]
    fn hostile_priorities_and_frames_do_not_crash() {
        for value in ["", "x", "-2147483648", "99999999999"] {
            let text = WIDTH.replace("PRIORITY=1", &format!("PRIORITY={value}"));
            assert_eq!(parsed(&text).priority, None, "{value}");
        }
        assert_eq!(read(None, &BTreeSet::new()), Ok(Vec::new()));
        assert!(read(Some(&[2, 0, 255, 255, 255, 255]), &BTreeSet::new()).is_err());
        assert!(read(Some(&[2]), &BTreeSet::new()).is_err());
    }
}
