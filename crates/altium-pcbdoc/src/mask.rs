//! The solder mask expansion: how far the mask opens past the edge of each bare pad.
//!
//! Worked out from our own CC0 test boards (see LEGAL.md): `/Rules6/Data` (records as in
//! `planes.rs`) holds one `RULEKIND=SolderMaskExpansion` record per board, with
//! `SCOPE1EXPRESSION=All`, `SCOPE2EXPRESSION=All`, `ENABLED=TRUE`, `PRIORITY=1` and the expansion
//! as `EXPANSION`, a length in mil. The `mask-expansion-*` boards give it as `0mil`, `1.9685mil`,
//! `5.9055mil` and `7.874mil` (0, 0.05, 0.15 and 0.2 mm); the others as `3.937mil` (0.1 mm),
//! except `one-linked-step-resistor`, which keeps `0mil`.
//!
//! Only the board-wide rule is read here: a rule for some objects only is not, and the board-wide
//! value is used for every pad that has none of its own. A pad's own settings (tented, a manual
//! expansion) are read in `copper.rs` and carried on the pad.
//!
//! The solder paste has the same kind of record, `RULEKIND=PasteMaskExpansion`. `paste` gives it
//! as `-1.9685mil` (-0.05 mm) and every other board as `0mil`. Altium's own paste Gerbers of
//! `all-features` have one opening for each of its 107 pads without a hole, on both sides and
//! also under a tented mask, and none for its 17 pads with a hole.
use board_model::{CopperItem, Layer, Note, PadPaste, Severity};
use std::collections::BTreeMap;

use crate::planes::rule_records;

/// Reads the board-wide `SolderMaskExpansion` rule: the enabled one for every object with the
/// best (lowest) priority. `None` when the file has no such rule. A negative expansion (Altium
/// allows one, to open the mask less than the pad) is read as 0, with a note.
pub(crate) fn expansion(data: Option<&[u8]>, notes: &mut Vec<Note>) -> Result<Option<f64>, String> {
    let (value, narrower) = board_wide(data, "SolderMaskExpansion")?;
    if narrower > 0 {
        notes.push(Note {
            severity: Severity::Info,
            message: format!(
                "{narrower} solder mask expansion rule(s) for some objects only are not read; \
                 the board-wide rule is used for every pad"
            ),
        });
    }
    Ok(value.map(|value| {
        if value < 0.0 {
            notes.push(Note {
                severity: Severity::Info,
                message: format!(
                    "the solder mask expansion is negative ({value:.4} mm); the mask is opened \
                     at the pad's edge instead"
                ),
            });
            0.0
        } else {
            value
        }
    }))
}

/// The `EXPANSION` of the enabled rule of this kind for every object with the best (lowest)
/// priority, and how many enabled rules of the kind are for some objects only.
fn board_wide(data: Option<&[u8]>, kind: &str) -> Result<(Option<f64>, usize), String> {
    let mut best: Option<(i64, f64)> = None;
    let mut narrower = 0usize;
    let Some(data) = data else {
        return Ok((None, narrower));
    };
    for rule in rule_records(data)? {
        if rule.get("RULEKIND").map(str::trim) != Some(kind)
            || rule.get("ENABLED").map(str::trim) == Some("FALSE")
        {
            continue;
        }
        let all = |key: &str| rule.get(key).is_none_or(|v| v.trim() == "All");
        if !(all("SCOPE1EXPRESSION") && all("SCOPE2EXPRESSION")) {
            narrower += 1;
            continue;
        }
        let Some(value) = rule.length_mm("EXPANSION")? else {
            continue;
        };
        let priority = rule
            .get("PRIORITY")
            .and_then(|p| p.trim().parse().ok())
            .unwrap_or(i64::MAX);
        if best.is_none_or(|(p, _)| priority < p) {
            best = Some((priority, value));
        }
    }
    Ok((best.map(|(_, value)| value), narrower))
}

/// Millimeters: a pad's copy of the rule's expansion is a whole number of file units.
const SAME_EXPANSION: f64 = 0.0001;

/// Keeps the paste settings that our boards explain, by index into `copper`: those of pads
/// without a hole on one face. A pad by the rule repeats the rule's value. When it has another
/// one, a rule for some objects only may hold for it, which no board of ours shows, so its paste
/// stays unknown, with a note.
pub(crate) fn pad_paste(
    stated: BTreeMap<usize, PadPaste>,
    rules: Option<&[u8]>,
    copper: &[CopperItem],
    layers: &[Layer],
    notes: &mut Vec<Note>,
) -> Result<BTreeMap<usize, PadPaste>, String> {
    let (rule, _) = board_wide(rules, "PasteMaskExpansion")?;
    // No board of ours shows what paste Altium makes on a pad with a hole that has a setting of
    // its own.
    let drilled = stated
        .iter()
        .filter(|(i, paste)| {
            matches!(paste, PadPaste::Own(_))
                && matches!(
                    copper.get(**i),
                    Some(
                        CopperItem::Pad { hole: Some(_), .. }
                            | CopperItem::PolygonPad { hole: Some(_), .. }
                    )
                )
        })
        .count();
    if drilled > 0 {
        notes.push(Note {
            severity: Severity::Dropped,
            message: format!(
                "{drilled} pad(s) with a hole have a solder paste expansion of their own; their \
                 paste was omitted, as whether they get any (pin in paste) is unknown"
            ),
        });
    }
    let on_one_face = |i: &usize| match copper.get(*i) {
        Some(
            CopperItem::Pad {
                layer, hole: None, ..
            }
            | CopperItem::PolygonPad {
                layer, hole: None, ..
            },
        ) => layers.get(*layer).is_some_and(|l| l.side.is_some()),
        _ => false,
    };
    let known = |paste: &PadPaste| match paste {
        PadPaste::Rule(own) => rule.is_some_and(|rule| (rule - own).abs() <= SAME_EXPANSION),
        PadPaste::Own(_) | PadPaste::Scaled { .. } | PadPaste::Off => true,
    };
    let (kept, unknown): (BTreeMap<_, _>, BTreeMap<_, _>) = stated
        .into_iter()
        .filter(|(i, _)| on_one_face(i))
        .partition(|(_, paste)| known(paste));
    if !unknown.is_empty() {
        notes.push(Note {
            severity: Severity::Info,
            message: format!(
                "{} pad(s) follow a solder paste rule that is not the board-wide one; whether \
                 they get paste is unknown",
                unknown.len()
            ),
        });
    }
    Ok(kept)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One `/Rules6/Data` record: a `u16` kind, a `u32` length, then the text.
    fn record(text: &str) -> Vec<u8> {
        let mut out = vec![0, 0];
        let len = u32::try_from(text.len()).unwrap_or(u32::MAX);
        out.extend(len.to_le_bytes());
        out.extend(text.as_bytes());
        out
    }

    fn mask_rule(scope: &str, priority: u32, enabled: bool, expansion: &str) -> Vec<u8> {
        record(&format!(
            "|RULEKIND=SolderMaskExpansion|NAME=Mask|ENABLED={}|PRIORITY={priority}\
             |SCOPE1EXPRESSION={scope}|SCOPE2EXPRESSION=All|EXPANSION={expansion}|",
            if enabled { "TRUE" } else { "FALSE" }
        ))
    }

    fn near(a: Option<f64>, b: f64) -> bool {
        a.is_some_and(|a| (a - b).abs() < 1e-9)
    }

    #[test]
    fn reads_the_board_wide_rule() -> Result<(), String> {
        let mut data = record("|RULEKIND=Clearance|NAME=Clearance|GAP=10mil|");
        data.extend(mask_rule("All", 1, true, "3.937mil"));
        let mut notes = Vec::new();
        assert!(near(expansion(Some(&data), &mut notes)?, 3.937 * 0.0254));
        assert!(notes.is_empty(), "{notes:?}");
        Ok(())
    }

    #[test]
    fn a_pad_that_does_not_repeat_the_board_wide_paste_rule_stays_unknown() -> Result<(), String> {
        let pad = |layer, hole| CopperItem::PolygonPad {
            number: None,
            net: None,
            inner: Vec::new(),
            layer,
            at: board_model::Point { x: 0.0, y: 0.0 },
            shapes: Vec::new(),
            bottom: None,
            hole,
            plated: false,
            owner: None,
            tented: [None; 2],
            mask_expansion: [None; 2],
        };
        let hole = board_model::Hole::Round { diameter: 1.0 };
        let layers = [Some(board_model::Side::Top), None].map(|side| Layer {
            name: String::new(),
            kind: board_model::LayerKind::Copper,
            side,
            position: None,
            purpose: None,
            pair: None,
            counts: None,
        });
        // Pads by the rule, with another value, set by hand, drilled, and on all copper.
        let copper = [
            pad(0, None),
            pad(0, None),
            pad(0, None),
            pad(0, Some(hole)),
            pad(1, None),
        ];
        let stated = BTreeMap::from([
            (0, PadPaste::Rule(-0.05)),
            (1, PadPaste::Rule(0.02)),
            (2, PadPaste::Own(0.1)),
            (3, PadPaste::Own(0.1)),
            (4, PadPaste::Rule(-0.05)),
        ]);
        let rule = record(
            "|RULEKIND=PasteMaskExpansion|ENABLED=TRUE|PRIORITY=1|SCOPE1EXPRESSION=All\
             |SCOPE2EXPRESSION=All|EXPANSION=-1.9685mil|",
        );
        let mut notes = Vec::new();
        let known = pad_paste(stated.clone(), Some(&rule), &copper, &layers, &mut notes)?;
        let wanted = BTreeMap::from([(0, PadPaste::Rule(-0.05)), (2, PadPaste::Own(0.1))]);
        assert_eq!(known, wanted);
        // Without a rule only the pad's own value is known.
        let known = pad_paste(stated, None, &copper, &layers, &mut notes)?;
        assert_eq!(known, BTreeMap::from([(2, PadPaste::Own(0.1))]));
        let counts: Vec<_> = notes
            .iter()
            .filter_map(|n| {
                n.message.strip_suffix(
                " pad(s) follow a solder paste rule that is not the board-wide one; whether they \
                 get paste is unknown",
            )
            })
            .collect();
        assert_eq!(counts, ["1", "2"]);
        // The drilled pad with a value of its own is named each time.
        let drilled = notes.iter().filter(|n| {
            n.message
                .starts_with("1 pad(s) with a hole have a solder paste")
        });
        assert_eq!(drilled.count(), 2);
        Ok(())
    }

    #[test]
    fn no_rule_or_no_stream_gives_none() -> Result<(), String> {
        let mut notes = Vec::new();
        assert_eq!(expansion(None, &mut notes)?, None);
        let data = record("|RULEKIND=Clearance|NAME=Clearance|GAP=10mil|");
        assert_eq!(expansion(Some(&data), &mut notes)?, None);
        assert!(notes.is_empty(), "{notes:?}");
        Ok(())
    }

    #[test]
    fn the_best_priority_wins_and_disabled_and_narrower_rules_are_skipped() -> Result<(), String> {
        let mut data = mask_rule("All", 2, true, "4mil");
        data.extend(mask_rule("All", 1, false, "8mil"));
        data.extend(mask_rule("InNet('GND')", 1, true, "6mil"));
        data.extend(mask_rule("All", 1, true, "2mil"));
        let mut notes = Vec::new();
        assert!(near(expansion(Some(&data), &mut notes)?, 2.0 * 0.0254));
        let [note] = notes.as_slice() else {
            return Err(format!("{notes:?}"));
        };
        assert!(note
            .message
            .starts_with("1 solder mask expansion rule(s) for some objects"));
        Ok(())
    }

    #[test]
    fn a_negative_expansion_is_read_as_zero_with_a_note() -> Result<(), String> {
        let data = mask_rule("All", 1, true, "-2mil");
        let mut notes = Vec::new();
        assert!(near(expansion(Some(&data), &mut notes)?, 0.0));
        assert_eq!(notes.len(), 1, "{notes:?}");
        Ok(())
    }
}
