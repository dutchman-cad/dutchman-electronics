//! Via protection observed in our k10-via-fill, k10-via-tenting-spans, and k10-via-protection
//! exports, matched by center and copper span.
use super::*;
use board_model::{CopperItem, Point};

/// The most vias looked at while the protection records look for theirs. A real record has one via;
/// only many vias and many records at one position come near this.
const MAX_VIA_TESTS: usize = 20_000_000;

fn note(severity: Severity, message: impl Into<String>) -> Note {
    Note {
        severity,
        message: message.into(),
    }
}

pub(super) fn recognized(layer: &MatrixLayer) -> bool {
    layer.kind == "DOCUMENT"
        && (layer.name.starts_with("FILLING_")
            || layer.name.starts_with("CAPPING_")
            || matches!(
                layer.name.as_str(),
                "PLUGGING_FRONT"
                    | "PLUGGING_BACK"
                    | "COVERING_FRONT"
                    | "COVERING_BACK"
                    | "TENTING_FRONT"
                    | "TENTING_BACK"
            ))
}

fn cell(p: Point) -> (i64, i64) {
    ((p.x / 0.002).floor() as i64, (p.y / 0.002).floor() as i64)
}

pub(super) fn read(
    job: &Job,
    tree: &dyn Tree,
    step: &str,
    board: &mut Board,
    notes: &mut Vec<Note>,
) -> Result<(), ReadError> {
    let mut grid: BTreeMap<(i64, i64), Vec<usize>> = BTreeMap::new();
    for (id, item) in board.copper.iter().enumerate() {
        if let CopperItem::Via { at, .. } = item {
            grid.entry(cell(*at)).or_default().push(id);
        }
    }
    let mut tests = Budget::new(
        MAX_VIA_TESTS,
        "too many vias and via protection records at one position",
    );
    let signals = job.signals();
    for layer in job.matrix.layers.iter().filter(|l| recognized(l)) {
        let Some(path) = layer_path(step, &layer.name, "features") else {
            continue;
        };
        let Some(bytes) = tree.file(&path, MAX_FEATURE_BYTES)? else {
            continue;
        };
        if layer.polarity != "POSITIVE" {
            notes.push(note(
                Severity::Dropped,
                "via protection with negative polarity is not read",
            ));
            continue;
        }
        let parsed = copper::parse(&bytes, job.info.units)?;
        // The records hold copies of all they need from the file.
        drop(bytes);
        let span = layer.span.as_ref().and_then(|(first, last)| {
            Some((
                signals.iter().position(|l| l.name == *first)?,
                signals.iter().position(|l| l.name == *last)?,
            ))
        });
        let mut lost = parsed.lost.values().copied().sum::<usize>();
        // KiCad marks the pads of covering and tenting as the via's own, and those of the other
        // protections as no via's (`k10-via-protection`). Both say which via they lie on.
        let places = parsed.found.into_iter().map(|(_, shape)| match shape {
            copper::Shape::Pad { at, .. } => Some(at),
            _ => None,
        });
        for place in places.chain(parsed.via_places) {
            let Some(at) = place else {
                lost = lost.saturating_add(1);
                continue;
            };
            let (x, y) = cell(at);
            let mut matched = false;
            for dx in [-1i64, 0, 1] {
                for dy in [-1i64, 0, 1] {
                    let Some(ids) = grid.get(&(x.saturating_add(dx), y.saturating_add(dy))) else {
                        continue;
                    };
                    tests.spend(ids.len())?;
                    for id in ids {
                        let Some(CopperItem::Via {
                            at: center,
                            layers,
                            protection,
                            tented,
                            ..
                        }) = board.copper.get_mut(*id)
                        else {
                            continue;
                        };
                        if (center.x - at.x).hypot(center.y - at.y) >= 0.001 {
                            continue;
                        }
                        if layer.name.starts_with("FILLING_") || layer.name.starts_with("CAPPING_")
                        {
                            let actual = layers
                                .or_else(|| signals.len().checked_sub(1).map(|last| (0, last)));
                            if span.is_none() || actual != span {
                                continue;
                            }
                            if layer.name.starts_with("FILLING_") {
                                protection.filled = Some(true);
                            } else {
                                protection.capped = Some(true);
                            }
                        } else if layer.name == "PLUGGING_FRONT" {
                            protection.plugged[0] = Some(true);
                        } else if layer.name == "PLUGGING_BACK" {
                            protection.plugged[1] = Some(true);
                        } else if layer.name == "COVERING_FRONT" {
                            protection.covered[0] = Some(true);
                        } else if layer.name == "COVERING_BACK" {
                            protection.covered[1] = Some(true);
                        } else if layer.name == "TENTING_FRONT" {
                            // The solder mask, read later, has the last word where there is one.
                            tented[0] = Some(true);
                        } else {
                            tented[1] = Some(true);
                        }
                        matched = true;
                    }
                }
            }
            if !matched {
                lost = lost.saturating_add(1);
            }
        }
        if lost > 0 {
            notes.push(note(
                Severity::Dropped,
                format!("{lost} via protection feature(s) could not be matched or read"),
            ));
        }
    }
    Ok(())
}
