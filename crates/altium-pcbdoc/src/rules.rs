//! Design rules: what `/Rules6/Data` says about the whole board, and what it says about some
//! objects only.
//!
//! Worked out from our own CC0 test boards (see LEGAL.md) and the numbers in their README.txt;
//! `docs/altium-design-rules.md` lists the evidence for each field. A record (see `planes.rs` for
//! its frame) is text: `RULEKIND`, `NAME`, `ENABLED`, `PRIORITY`, `SCOPE1EXPRESSION`,
//! `SCOPE2EXPRESSION`, and the fields of its kind. The two kinds whose values a README states and
//! the neutral format has a constraint for are:
//!
//! - `RULEKIND=Width` with `MINLIMIT`, `PREFEREDWIDTH` (Altium's spelling), and `MAXLIMIT`:
//!   0.150, 0.200, and 0.500 on `dense-board`, set for both copper layers. That board also
//!   stores 10mil for thirty layers it does not have, as `MIDLAYERn_MINWIDTH` and so on, so
//!   the three main fields are not the values of an inner layer once those fields are there.
//! - `RULEKIND=Clearance` with `GAP` and `GENERICCLEARANCE`, both 0.254 on `dense-board`. No
//!   board tells the two apart, so a rule where they differ is not read. Nor is one with a table
//!   in `OBJECTCLEARANCES`, or for anything but different nets on the same layer.
//!
//! Every other kind, scope, and value keeps its record as written, and [`DesignRule::constraint`]
//! or [`DesignRule::board_wide`] says that it was not read. We add no note here: the rules are
//! handed over whole, and whoever converts them says what the target cannot hold.
//!
//! `/DifferentialPairs6/Data` is empty on every test board, so its records are not read.

use board_model::{DesignRule, Layer, LayerKind, Note, RuleConstraint, Severity};

use crate::board::Properties;
use crate::planes::rule_records;

/// Lengths closer than this, in mm, are the same: the file keeps four decimals of a mil.
const SAME_LENGTH: f64 = 1e-6;

/// Whether the board has signal copper between its outer layers. The layer that stands for all
/// copper has no side either, but it is no layer of its own.
pub(crate) fn has_inner_signal_layers(layers: &[Layer]) -> bool {
    layers
        .iter()
        .any(|l| l.kind == LayerKind::Copper && l.side.is_none() && l.name != "Multi-Layer")
}

/// Reads every rule of `/Rules6/Data`, in the file's order. A value that cannot be read leaves
/// its rule without a constraint; only a broken record frame is an error.
pub(crate) fn read(data: Option<&[u8]>, inner_layers: bool) -> Result<Vec<DesignRule>, String> {
    let records = match data {
        Some(data) => rule_records(data)?,
        None => Vec::new(),
    };
    Ok(records
        .into_iter()
        .map(|record| rule(record, inner_layers))
        .collect())
}

fn rule(record: Properties, inner_layers: bool) -> DesignRule {
    let text = |key: &str| record.get(key).unwrap_or_default().trim().to_string();
    let scopes: Vec<String> = ["SCOPE1EXPRESSION", "SCOPE2EXPRESSION"]
        .into_iter()
        .filter_map(|key| record.get(key))
        .map(|scope| scope.trim().to_string())
        .collect();
    let kind = text("RULEKIND");
    let constraint = match kind.as_str() {
        "Width" => width(&record, inner_layers),
        "Clearance" => clearance(&record),
        _ => None,
    };
    DesignRule {
        name: text("NAME"),
        // Both scopes must be there and say so: a missing one is unknown, not every object.
        board_wide: scopes.len() == 2 && scopes.iter().all(|s| s == "All"),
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

/// A length of zero or more, when the field holds one.
fn length(record: &Properties, key: &str) -> Option<f64> {
    record.length_mm(key).ok().flatten().filter(|&mm| mm >= 0.0)
}

fn says(record: &Properties, key: &str, value: &str) -> bool {
    record.get(key).map(str::trim) == Some(value)
}

fn width(record: &Properties, inner_layers: bool) -> Option<RuleConstraint> {
    if !says(record, "NETSCOPE", "AnyNet") || !says(record, "LAYERKIND", "SameLayer") {
        return None;
    }
    // Values for single layers. Those for the inner layers matter only on a board that has some;
    // no test board shows any for an outer layer.
    let unread_layer = record.fields().keys().any(|key| {
        ["_MINWIDTH", "_PREFWIDTH", "_MAXWIDTH"]
            .into_iter()
            .find_map(|end| key.strip_suffix(end))
            .is_some_and(|layer| inner_layers || !layer.starts_with("MIDLAYER"))
    });
    if unread_layer {
        return None;
    }
    let min = length(record, "MINLIMIT")?;
    let preferred = length(record, "PREFEREDWIDTH")?;
    let max = length(record, "MAXLIMIT")?;
    (min <= preferred && preferred <= max).then_some(RuleConstraint::TrackWidth {
        min,
        preferred,
        max,
    })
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

/// The note for differential pairs, or `None` when the file has none. A `Header` stream is a
/// `u32`, the number of records in the `Data` beside it: so it is for the rules, nets, classes,
/// polygons, and components of every test board, and it is 0 beside their empty pairs.
pub(crate) fn pairs_note(header: Option<&[u8]>, data_len: u64) -> Option<Note> {
    let count = header
        .and_then(|h| <[u8; 4]>::try_from(h).ok())
        .map(u32::from_le_bytes)
        .filter(|&n| n > 0);
    let pairs = match count {
        Some(1) => "1 differential pair".to_string(),
        Some(n) => format!("{n} differential pairs"),
        None if data_len == 0 => return None,
        None => "an unknown number of differential pairs".to_string(),
    };
    Some(Note {
        severity: Severity::Dropped,
        message: format!(
            "{pairs} omitted: the records in /DifferentialPairs6/Data ({data_len} bytes) are not \
             read yet"
        ),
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

    fn parsed(text: &str, inner_layers: bool) -> DesignRule {
        rule(Properties::parse(text.as_bytes()), inner_layers)
    }

    #[test]
    fn values_no_board_shows_are_not_read() {
        assert!(parsed(WIDTH, true).constraint.is_some());
        assert!(parsed(CLEARANCE, true).constraint.is_some());
        for (from, to) in [
            ("MINLIMIT=5.9055mil", "MINLIMIT=0.15mm"),
            ("MINLIMIT=5.9055mil", "MINLIMIT=-1mil"),
            ("MINLIMIT=5.9055mil", "MINLIMIT=20mil"),
            ("PREFEREDWIDTH=7.874mil", "PREFEREDWIDTH=20mil"),
            ("MAXLIMIT=19.685mil", "MAXLIMIT=NaNmil"),
            ("|MAXLIMIT=19.685mil", ""),
            ("NETSCOPE=AnyNet", "NETSCOPE=SameNet"),
            ("|NAME=Width", "|NAME=Width|TOPLAYER_MINWIDTH=10mil"),
        ] {
            let text = WIDTH.replace(from, to);
            assert_ne!(text, WIDTH);
            assert_eq!(parsed(&text, false).constraint, None, "{to}");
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
            assert_eq!(parsed(&text, false).constraint, None, "{to}");
        }
    }

    #[test]
    fn inner_layer_widths_count_only_on_a_board_with_inner_layers() {
        let text = format!("{WIDTH}|MIDLAYER1_MINWIDTH=10mil");
        assert!(parsed(&text, false).constraint.is_some());
        assert_eq!(parsed(&text, true).constraint, None);
    }

    #[test]
    fn only_two_scopes_of_all_are_board_wide() {
        assert!(parsed(WIDTH, false).board_wide);
        for (from, to) in [
            ("SCOPE1EXPRESSION=All", "SCOPE1EXPRESSION=InNet('GND')"),
            ("SCOPE2EXPRESSION=All", "SCOPE2EXPRESSION=IsPad"),
            ("SCOPE1EXPRESSION=All", "SCOPE1EXPRESSION="),
            ("|SCOPE2EXPRESSION=All", ""),
        ] {
            let rule = parsed(&WIDTH.replace(from, to), false);
            assert!(!rule.board_wide, "{to}");
            assert_eq!(rule.name, "Width");
        }
        let rule = parsed(&WIDTH.replace("=All|SCOPE2", "=InNet('GND')|SCOPE2"), false);
        assert_eq!(rule.scopes, ["InNet('GND')", "All"]);
    }

    #[test]
    fn a_rule_is_on_only_when_the_file_says_so() {
        assert!(parsed(WIDTH, false).enabled);
        assert!(!parsed(&WIDTH.replace("ENABLED=TRUE", "ENABLED=FALSE"), false).enabled);
        assert!(!parsed(&WIDTH.replace("|ENABLED=TRUE", ""), false).enabled);
    }

    #[test]
    fn hostile_priorities_and_frames_do_not_crash() {
        for value in ["", "x", "-2147483648", "99999999999"] {
            let text = WIDTH.replace("PRIORITY=1", &format!("PRIORITY={value}"));
            assert_eq!(parsed(&text, false).priority, None, "{value}");
        }
        assert_eq!(read(None, false), Ok(Vec::new()));
        assert!(read(Some(&[2, 0, 255, 255, 255, 255]), false).is_err());
        assert!(read(Some(&[2]), false).is_err());
    }

    #[test]
    fn pairs_are_counted() {
        let message = |header: Option<&[u8]>, len| pairs_note(header, len).map(|n| n.message);
        assert_eq!(message(None, 0), None);
        assert_eq!(message(Some(&[0; 4]), 0), None);
        for (header, len, start) in [
            (Some(&[1, 0, 0, 0][..]), 200, "1 differential pair omitted"),
            (Some(&[2, 0, 0, 0][..]), 0, "2 differential pairs omitted"),
            (Some(&[2][..]), 9, "an unknown number of differential pairs"),
            (None, 9, "an unknown number of differential pairs"),
        ] {
            assert!(message(header, len).is_some_and(|m| m.starts_with(start)));
        }
    }
}
