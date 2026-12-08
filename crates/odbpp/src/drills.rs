//! Drill observations are recorded with fixture paths in docs/odbpp/format-notes.md.
use super::*;
use board_model::{CopperItem, Hole, LayerKind, PadShape, Point};

fn number(s: &str) -> Result<f64, ReadError> {
    s.parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && v.abs() <= 100_000.0)
        .ok_or_else(|| bad("drills: invalid or excessive number"))
}

fn tools(bytes: &[u8]) -> Result<Vec<(f64, String)>, ReadError> {
    let mut out = Vec::new();
    let mut block = None::<BTreeMap<&str, &str>>;
    for line in text_lines(bytes, MAX_FEATURE_BYTES, "drill tools")? {
        match line {
            "TOOLS {" if block.is_none() => block = Some(BTreeMap::new()),
            "}" => {
                let b = block
                    .take()
                    .ok_or_else(|| bad("drills: unexpected tools close"))?;
                let d = number(
                    b.get("FINISH_SIZE")
                        .ok_or_else(|| bad("drills: missing finish size"))?,
                )?;
                let kind = b
                    .get("TYPE")
                    .ok_or_else(|| bad("drills: missing tool type"))?;
                if d <= 0.0 || out.len() >= 4096 {
                    return Err(bad("drills: size or tool count limit"));
                }
                let drill = number(
                    b.get("DRILL_SIZE")
                        .ok_or_else(|| bad("drills: missing drill size"))?,
                )?;
                if (drill - d).abs() > 0.000001 {
                    return Err(bad("drills: unequal finish and drill sizes are unmeasured"));
                }
                out.push((d, kind.to_string()));
            }
            _ => {
                if let Some(b) = block.as_mut() {
                    let (k, v) =
                        key_value(line).ok_or_else(|| bad("drills: invalid tool field"))?;
                    if b.len() >= 64 || b.insert(k, v).is_some() {
                        return Err(bad("drills: duplicate or excessive tool fields"));
                    }
                    if ![
                        "NUM",
                        "TYPE",
                        "TYPE2",
                        "MIN_TOL",
                        "MAX_TOL",
                        "BIT",
                        "FINISH_SIZE",
                        "DRILL_SIZE",
                    ]
                    .contains(&k)
                    {
                        return Err(bad("drills: unmeasured tool field"));
                    }
                    if (k == "TYPE2" && v != "STANDARD")
                        || (["MIN_TOL", "MAX_TOL"].contains(&k) && v != "0")
                        || (k == "BIT" && !v.is_empty())
                    {
                        return Err(bad("drills: unmeasured tool settings"));
                    }
                } else if !["UNITS=MM", "THICKNESS=0", "USER_PARAMS="].contains(&line) {
                    return Err(bad("drills: unmeasured tools header"));
                }
            }
        }
    }
    if block.is_some() {
        return Err(bad("drills: unclosed tool"));
    }
    Ok(out)
}

pub(super) fn read(
    tree: &dyn Tree,
    step: &str,
    matrix: &Matrix,
    board: &mut Board,
    notes: &mut Vec<Note>,
) -> Result<(), ReadError> {
    let mut deferred = 0usize;
    for layer in matrix.layers.iter().filter(|l| l.kind == "DRILL") {
        let path = |file| {
            layer_path(step, &layer.name, file).ok_or_else(|| bad("drills: invalid layer folder"))
        };
        let bytes = tree
            .file(&path("tools")?, MAX_FEATURE_BYTES)?
            .ok_or_else(|| bad("drills: missing tools"))?;
        let tools = tools(&bytes)?;
        let span = layer
            .span
            .as_ref()
            .ok_or_else(|| bad("drills: missing span"))?;
        let index = |name: &str| {
            board
                .layers
                .iter()
                .position(|l| l.kind == LayerKind::Copper && l.name == name)
                .ok_or_else(|| bad("drills: unknown span endpoint"))
        };
        let endpoints = (index(&span.0)?, index(&span.1)?);
        if endpoints.0 >= endpoints.1 {
            return Err(bad("drills: reversed or empty span"));
        }
        let bytes = tree
            .file(&path("features")?, MAX_FEATURE_BYTES)?
            .ok_or_else(|| bad("drills: missing features"))?;
        let mut symbols = BTreeMap::new();
        let mut hits = 0usize;
        let mut dropped = 0usize;
        for line in text_lines(&bytes, MAX_FEATURE_BYTES, "drill features")? {
            if let Some(units) = line.strip_prefix("UNITS=") {
                if units != "MM" {
                    return Err(bad("drills: unmeasured feature units"));
                }
            } else if let Some(count) = line.strip_prefix("F ") {
                if count
                    .parse::<usize>()
                    .ok()
                    .filter(|n| *n <= 100_000)
                    .is_none()
                {
                    return Err(bad("drills: declared count limit"));
                }
            } else if let Some(s) = line.strip_prefix('$') {
                let (id, name) = s
                    .split_once(' ')
                    .ok_or_else(|| bad("drills: invalid symbol"))?;
                if symbols.len() >= 4096 || symbols.insert(id, name).is_some() {
                    return Err(bad("drills: symbol count or duplicate"));
                }
            } else if line.starts_with("P ") {
                hits = hits.saturating_add(1);
                if hits > 100_000 || board.copper.len() >= 100_000 {
                    return Err(bad("drills: hit count limit"));
                }
                let fields: Vec<_> = line
                    .split(';')
                    .next()
                    .unwrap_or_default()
                    .split_whitespace()
                    .collect();
                let [_, x, y, symbol, "P", "0", "8", "0.0"] = fields.as_slice() else {
                    dropped = dropped.saturating_add(1);
                    continue;
                };
                let at = Point {
                    x: number(x)?,
                    y: number(y)?,
                };
                let Some(size) = symbols.get(symbol).and_then(|s| s.strip_prefix('r')) else {
                    dropped = dropped.saturating_add(1);
                    continue;
                };
                let d = number(size)? / 1000.0;
                let matches: Vec<_> = tools
                    .iter()
                    .filter(|(size, _)| (*size - d).abs() < 0.000001)
                    .collect();
                let [(diameter, kind)] = matches.as_slice() else {
                    return Err(bad("drills: ambiguous or missing tool size"));
                };
                if kind == "VIA" {
                    board.copper.push(CopperItem::Via {
                        at,
                        diameter: *diameter,
                        drill: *diameter,
                        layers: Some(endpoints),
                        tented: [None; 2],
                        mask_expansion: [None; 2],
                    });
                    deferred = deferred.saturating_add(1);
                } else if kind == "PLATED" || kind == "NON_PLATED" {
                    if endpoints
                        != (
                            0,
                            board
                                .layers
                                .iter()
                                .rposition(|l| l.kind == LayerKind::Copper)
                                .ok_or_else(|| bad("drills: no copper"))?,
                        )
                    {
                        dropped = dropped.saturating_add(1);
                        continue;
                    }
                    board.copper.push(CopperItem::Pad {
                        inner: Vec::new(),
                        layer: endpoints.0,
                        at,
                        shape: PadShape::Round,
                        size_x: *diameter,
                        size_y: *diameter,
                        bottom: None,
                        rotation_deg: 0.0,
                        hole: Some(Hole::Round {
                            diameter: *diameter,
                        }),
                        plated: kind == "PLATED",
                        owner: None,
                        tented: [None; 2],
                        mask_expansion: [None; 2],
                    });
                    deferred = deferred.saturating_add(1);
                } else {
                    dropped = dropped.saturating_add(1);
                }
            } else if !(line.starts_with(['#', '@', '&'])
                || line.starts_with("F ")
                || line == "UNITS=MM")
            {
                dropped = dropped.saturating_add(1);
            }
        }
        if dropped > 0 {
            notes.push(Note { severity: Severity::Dropped, message: format!("ODB++: {dropped} drill record(s) on {} are not understood (including any slots)", layer.name) });
        }
    }
    if deferred > 0 {
        notes.push(Note { severity: Severity::Info, message: format!("ODB++: {deferred} drill hit(s) use finished hole sizes; copper pad diameters and ownership await copper matching; placeholder pad diameters equal the hole, tenting is unknown") });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hostile_tools_are_errors() {
        for text in [
            "TOOLS {\nFINISH_SIZE=NaN\nTYPE=VIA\n}",
            "TOOLS {\nFINISH_SIZE=-1\nTYPE=VIA\n}",
            "TOOLS {",
            "}",
            "UNITS=INCH",
            "TOOLS {\nTYPE=VIA\nTYPE=VIA\n}",
        ] {
            assert!(tools(text.as_bytes()).is_err(), "{text}");
        }
        assert!(tools("x".repeat(4097).as_bytes()).is_err());
        assert!(tools(&[255]).is_err());
        assert!(number("1e200").is_err());
        assert!(number("inf").is_err());
    }
}
