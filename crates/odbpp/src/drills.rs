//! Drills and vias: the drill layers' tools and hits, joined to the copper read before them the
//! way our IPC-2581 reader joins them: a hole at a through pad's center gives that pad (on each
//! layer that has one) its hole and plating, a via hit takes its ring from the via pads at its
//! center, and a plated or unplated hole with no copper pad becomes a round pad of its own size.
//! Drill observations are recorded with fixture paths in docs/odbpp/format-notes.md.
use super::*;
use crate::copper::Vias;
use board_model::{CopperItem, Hole, LayerKind, PadShape, Point};

/// Positions this close, in mm, are the same position.
const TOLERANCE: f64 = 0.001;
/// The most pads looked at while the hits look for theirs. A real hit has about one pad on each
/// copper layer; only many pads and many hits at one position come near this.
const MAX_PAD_TESTS: usize = 20_000_000;

/// Points bucketed by cell, to find the ones within [`TOLERANCE`] of another without comparing
/// every pair.
#[derive(Default)]
struct Grid {
    cells: BTreeMap<(i64, i64), Vec<usize>>,
}

impl Grid {
    fn cell(p: Point) -> (i64, i64) {
        // A float to integer cast saturates; the cell only has to be the same for the same point.
        (
            (p.x / (2.0 * TOLERANCE)).floor() as i64,
            (p.y / (2.0 * TOLERANCE)).floor() as i64,
        )
    }

    fn add(&mut self, p: Point, id: usize) {
        self.cells.entry(Self::cell(p)).or_default().push(id);
    }

    /// The ids stored near `p`, in the order of their addition within each cell. Each id
    /// spends one of `tests`.
    fn near(&self, p: Point, tests: &mut Budget) -> Result<Vec<usize>, ReadError> {
        let (cx, cy) = Self::cell(p);
        let mut out = Vec::new();
        for dx in [-1i64, 0, 1] {
            for dy in [-1i64, 0, 1] {
                if let Some(ids) = self
                    .cells
                    .get(&(cx.saturating_add(dx), cy.saturating_add(dy)))
                {
                    tests.spend(ids.len())?;
                    out.extend(ids.iter().copied());
                }
            }
        }
        out.sort_unstable();
        Ok(out)
    }
}

fn close(a: Point, b: Point) -> bool {
    (a.x - b.x).hypot(a.y - b.y) < TOLERANCE
}

/// A via hit waiting for its pad.
struct ViaHit {
    at: Point,
    drill: f64,
    span: (usize, usize),
}

/// A hole hit of a through drill layer waiting for its pad.
struct HoleHit {
    at: Point,
    /// Width and height of the hole before its turn; equal for a round hole.
    size: (f64, f64),
    /// Counter-clockwise, in degrees.
    turn: f64,
    plated: bool,
    layer: usize,
}

fn number(s: &str) -> Result<f64, ReadError> {
    s.parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && v.abs() <= 100_000.0)
        .ok_or_else(|| bad("drills: invalid or excessive number"))
}

struct Tool {
    /// The finished size, which the hole gets.
    finish: f64,
    /// The drill's own size, when the file gives another one: a hit may name either.
    drill: Option<f64>,
    /// `None` for a tool without a type, which cannot be used.
    kind: Option<String>,
}

impl Tool {
    fn has_size(&self, size: f64) -> bool {
        [Some(self.finish), self.drill]
            .into_iter()
            .flatten()
            .any(|own| (own - size).abs() < 0.000001)
    }
}

/// A drill layer's tools.
#[derive(Default)]
struct Tools {
    tools: Vec<Tool>,
    /// Tools that cannot be used: no finished size or no type.
    unusable: usize,
    /// Tools whose drill size is another one than the finished size, or is not given.
    two_sizes: usize,
    /// Settings that are not read (tolerances, bit names, header lines).
    settings: usize,
}

fn tools(bytes: &[u8]) -> Result<Tools, ReadError> {
    let mut out = Tools::default();
    let mut blocks = 0usize;
    let mut block = None::<BTreeMap<&str, &str>>;
    for line in text_lines(bytes, MAX_FEATURE_BYTES, "drill tools")? {
        match line {
            "TOOLS {" if block.is_none() => block = Some(BTreeMap::new()),
            "}" => {
                let b = block
                    .take()
                    .ok_or_else(|| bad("drills: unexpected tools close"))?;
                blocks = blocks.saturating_add(1);
                if blocks > 4096 {
                    return Err(bad("drills: tool count limit"));
                }
                let size = |key: &str| b.get(key).and_then(|v| number(v).ok()).filter(|v| *v > 0.0);
                let d = size("FINISH_SIZE");
                let kind = b
                    .get("TYPE")
                    .filter(|_| d.is_some())
                    .map(|kind| kind.to_string());
                if kind.is_none() {
                    out.unusable = out.unusable.saturating_add(1);
                }
                if let Some(finish) = d {
                    // In our exports the two are equal. The file names the finished one, so that
                    // is the hole.
                    let own = size("DRILL_SIZE");
                    let drill = own.filter(|own| (own - finish).abs() > 0.000001);
                    if kind.is_some() && (own.is_none() || drill.is_some()) {
                        out.two_sizes = out.two_sizes.saturating_add(1);
                    }
                    out.tools.push(Tool {
                        finish,
                        drill,
                        kind,
                    });
                }
            }
            _ => {
                if let Some(b) = block.as_mut() {
                    let (k, v) =
                        key_value(line).ok_or_else(|| bad("drills: invalid tool field"))?;
                    if b.len() >= 64 || b.insert(k, v).is_some() {
                        return Err(bad("drills: duplicate or excessive tool fields"));
                    }
                    let read = [
                        "NUM",
                        "TYPE",
                        "TYPE2",
                        "MIN_TOL",
                        "MAX_TOL",
                        "BIT",
                        "FINISH_SIZE",
                        "DRILL_SIZE",
                    ]
                    .contains(&k);
                    if !read
                        || (k == "TYPE2" && v != "STANDARD")
                        || (["MIN_TOL", "MAX_TOL"].contains(&k) && v != "0")
                        || (k == "BIT" && !v.is_empty())
                    {
                        out.settings = out.settings.saturating_add(1);
                    }
                } else if line.starts_with("UNITS=") && line != "UNITS=MM" {
                    return Err(bad("drills: unmeasured tools units"));
                } else if !["UNITS=MM", "THICKNESS=0", "USER_PARAMS="].contains(&line) {
                    out.settings = out.settings.saturating_add(1);
                }
            }
        }
    }
    if block.is_some() {
        return Err(bad("drills: unclosed tool"));
    }
    Ok(out)
}

/// The hole of a hit, in the frame of a pad turned by `pad_turn` degrees.
fn hole_of(size: (f64, f64), turn: f64, pad_turn: f64) -> Hole {
    if (size.0 - size.1).abs() < 0.000001 {
        return Hole::Round { diameter: size.0 };
    }
    // `Hole::slot` takes the length along x first turned; a slot taller than wide swaps.
    Hole::slot(size.1, size.0, turn - pad_turn).0
}

/// The sizes of an `oval<width>x<height>` symbol in mm.
fn oval(name: &str) -> Option<(f64, f64)> {
    let (w, h) = name.strip_prefix("oval")?.split_once('x')?;
    let um = |s: &str| number(s).ok().filter(|v| *v > 0.0).map(|v| v / 1000.0);
    Some((um(w)?, um(h)?))
}

/// True when the drill layer's tools are all unplated (`NON_PLATED`), for the `layers` listing.
pub(super) fn all_unplated(tree: &dyn Tree, step: &str, name: &str) -> bool {
    let Some(path) = layer_path(step, name, "tools") else {
        return false;
    };
    let Ok(Some(bytes)) = tree.file(&path, MAX_FEATURE_BYTES) else {
        return false;
    };
    let Ok(found) = tools(&bytes) else {
        return false;
    };
    !found.tools.is_empty()
        && found
            .tools
            .iter()
            .all(|tool| tool.kind.as_deref() == Some("NON_PLATED"))
}

/// The hits of a drill layer's features file, counted as pads (as the IPC-2581 listing counts
/// its hole records); `None` when the layer has no readable file.
pub(super) fn counts(tree: &dyn Tree, step: &str, name: &str) -> Option<LayerCounts> {
    let path = layer_path(step, name, "features")?;
    let bytes = tree.file(&path, MAX_FEATURE_BYTES).ok()??;
    let lines = text_lines(&bytes, MAX_FEATURE_BYTES, "drill features").ok()?;
    Some(LayerCounts {
        pads: lines.iter().filter(|l| l.starts_with("P ")).count(),
        ..LayerCounts::default()
    })
}

pub(super) fn read(
    tree: &dyn Tree,
    step: &str,
    matrix: &Matrix,
    board: &mut Board,
    vias: &Vias,
    notes: &mut Vec<Note>,
) -> Result<(), ReadError> {
    let mut via_hits: Vec<ViaHit> = Vec::new();
    let mut hole_hits: Vec<HoleHit> = Vec::new();
    for layer in matrix.layers.iter().filter(|l| l.kind == "DRILL") {
        let path = |file| {
            layer_path(step, &layer.name, file).ok_or_else(|| bad("drills: invalid layer folder"))
        };
        let bytes = tree
            .file(&path("tools")?, MAX_FEATURE_BYTES)?
            .ok_or_else(|| bad("drills: missing tools"))?;
        let Tools {
            tools,
            unusable,
            two_sizes,
            settings,
        } = tools(&bytes)?;
        for (count, what) in [
            (
                unusable,
                "drill tool(s) without a usable finished size or type; their hits are omitted",
            ),
            (
                two_sizes,
                "drill tool(s) whose drill size is not the finished size; each hole has the \
                 finished size, and the drill size is omitted",
            ),
            (settings, "drill tool setting(s) omitted"),
        ] {
            if count > 0 {
                notes.push(Note {
                    severity: Severity::Dropped,
                    message: format!("ODB++: {}: {count} {what}", layer.name),
                });
            }
        }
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
        // The attribute `.drill` says what a hit is: 0 plated, 1 unplated, 2 via.
        let mut drill_attribute = None;
        let mut no_tool = 0usize;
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
                if hits > 100_000 || via_hits.len().saturating_add(hole_hits.len()) >= 100_000 {
                    return Err(bad("drills: hit count limit"));
                }
                let mut sides = line.split(';');
                let fields: Vec<_> = sides
                    .next()
                    .unwrap_or_default()
                    .split_whitespace()
                    .collect();
                let meant = sides
                    .next()
                    .unwrap_or_default()
                    .split(',')
                    .filter_map(|a| a.trim().split_once('='))
                    .find(|(name, _)| Some(*name) == drill_attribute)
                    .and_then(|(_, value)| match value {
                        "0" => Some("PLATED"),
                        "1" => Some("NON_PLATED"),
                        "2" => Some("VIA"),
                        _ => None,
                    });
                // `8`: the angle is clockwise.
                let [_, x, y, symbol, "P", "0", "8", angle] = fields.as_slice() else {
                    dropped = dropped.saturating_add(1);
                    continue;
                };
                let (Ok(x), Ok(y)) = (number(x), number(y)) else {
                    dropped = dropped.saturating_add(1);
                    continue;
                };
                let at = Point { x, y };
                let Ok(angle) = number(angle) else {
                    dropped = dropped.saturating_add(1);
                    continue;
                };
                let turn = (360.0 - angle.rem_euclid(360.0)).rem_euclid(360.0);
                let name = symbols.get(symbol).copied().unwrap_or_default();
                // A slot has no tool: its sizes are the symbol's, its plating the attribute's.
                let (size, kind) = if let Some(size) = oval(name) {
                    match meant {
                        Some(kind @ ("PLATED" | "NON_PLATED")) => (size, kind),
                        _ => {
                            dropped = dropped.saturating_add(1);
                            continue;
                        }
                    }
                } else {
                    let Some(size) = name.strip_prefix('r') else {
                        dropped = dropped.saturating_add(1);
                        continue;
                    };
                    let Ok(size) = number(size) else {
                        dropped = dropped.saturating_add(1);
                        continue;
                    };
                    let d = size / 1000.0;
                    let mut matches: Vec<_> =
                        tools.iter().filter(|tool| tool.has_size(d)).collect();
                    let agree = |found: &[&Tool]| {
                        found.windows(2).all(|pair| {
                            matches!(pair, [a, b] if a.kind == b.kind && a.finish == b.finish)
                        })
                    };
                    // A via and a pad may be drilled with one size, each by its own tool: the
                    // hit then says which it is.
                    if !agree(&matches) {
                        matches.retain(|tool| tool.kind.as_deref() == meant);
                    }
                    let known = matches.first().copied().filter(|_| agree(&matches));
                    let Some((diameter, kind)) =
                        known.and_then(|tool| Some((tool.finish, tool.kind.as_deref()?)))
                    else {
                        no_tool = no_tool.saturating_add(1);
                        continue;
                    };
                    ((diameter, diameter), kind)
                };
                if kind == "VIA" {
                    via_hits.push(ViaHit {
                        at,
                        drill: size.0,
                        span: endpoints,
                    });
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
                    hole_hits.push(HoleHit {
                        at,
                        size,
                        turn,
                        plated: kind == "PLATED",
                        layer: endpoints.0,
                    });
                } else {
                    dropped = dropped.saturating_add(1);
                }
            } else if let Some((id, ".drill")) =
                line.strip_prefix('@').and_then(|a| a.split_once(' '))
            {
                drill_attribute = Some(id);
            } else if !(line.starts_with(['#', '@', '&'])
                || line.starts_with("F ")
                || line == "UNITS=MM")
            {
                dropped = dropped.saturating_add(1);
            }
        }
        if dropped > 0 {
            notes.push(Note { severity: Severity::Dropped, message: format!("ODB++: {dropped} drill record(s) on {} are not understood and are omitted; a missing plated hole or via can open a net", layer.name) });
        }
        if no_tool > 0 {
            notes.push(Note {
                severity: Severity::Dropped,
                message: format!("ODB++: {no_tool} drill hit(s) on {} have no one tool that can be used and are omitted; a missing plated hole or via can open a net", layer.name),
            });
        }
    }
    // Vias: the ring comes from the round via pads at the hit.
    let mut tests = Budget::new(
        MAX_PAD_TESTS,
        "drills: too many pads and hits at one position",
    );
    let mut names = Budget::new(MAX_NET_NAME_BYTES, "drills: the net names are too long");
    let mut pads = Grid::default();
    for (id, (_, at, _, _)) in vias.round.iter().enumerate() {
        pads.add(*at, id);
    }
    let mut used = vec![false; vias.round.len()];
    let mut bare_vias = 0usize;
    for hit in via_hits {
        let found: Vec<usize> = pads
            .near(hit.at, &mut tests)?
            .into_iter()
            .filter(|i| {
                // A pad on a layer the drill does not reach is another via's.
                vias.round.get(*i).is_some_and(|(layer, at, _, _)| {
                    (hit.span.0..=hit.span.1).contains(layer) && close(*at, hit.at)
                })
            })
            .collect();
        // Each layer's ring is its widest via pad there. A layer without one is not listed: the
        // file says nothing of it.
        let mut sizes: BTreeMap<usize, f64> = BTreeMap::new();
        for (layer, _, d, _) in found.iter().filter_map(|i| vias.round.get(*i)) {
            let size = sizes.entry(*layer).or_insert(*d);
            *size = size.max(*d);
        }
        // The via's own size is that of its topmost layer with a pad, which also gives its net.
        let ring = found
            .iter()
            .filter_map(|i| vias.round.get(*i))
            .min_by_key(|(layer, _, _, _)| *layer)
            .map(|(layer, _, d, net)| (sizes.get(layer).copied().unwrap_or(*d), net.clone()));
        let net = ring.as_ref().and_then(|(_, net)| net.as_ref());
        names.spend(net.map_or(0, String::len))?;
        for i in found {
            if let Some(u) = used.get_mut(i) {
                *u = true;
            }
        }
        if ring.is_none() {
            bare_vias = bare_vias.saturating_add(1);
            // The hit names no net.
            board.nets_stated = false;
        }
        if let Some((own, _)) = ring.as_ref() {
            let others: Vec<(usize, f64)> = sizes
                .into_iter()
                .filter(|(_, size)| (size - own).abs() > 0.000001)
                .collect();
            if !others.is_empty() {
                board.via_rings.insert(board.copper.len(), others);
            }
        }
        board.copper.push(CopperItem::Via {
            protection: Default::default(),
            net: ring.as_ref().and_then(|(_, net)| net.clone()),
            at: hit.at,
            diameter: ring.map_or(hit.drill, |(d, _)| d),
            drill: hit.drill,
            layers: Some(hit.span),
            tented: [None; 2],
            mask_expansion: [None; 2],
        });
    }
    let matched = used.iter().filter(|u| **u).count();
    let loose = vias.total.saturating_sub(matched);
    if loose > 0 {
        notes.push(Note {
            severity: Severity::Dropped,
            message: format!(
                "ODB++: {loose} via pad(s) on copper layers match no via drill hit and are omitted"
            ),
        });
    }
    if bare_vias > 0 {
        notes.push(Note {
            severity: Severity::Info,
            message: format!("ODB++: {bare_vias} via drill hit(s) match no round via pad; their ring diameter is the drill's, and tenting is unknown"),
        });
    }

    // Holes: they go into the copper pads at their centers, on every layer that has one.
    let mut grid = Grid::default();
    for (id, item) in board.copper.iter().enumerate() {
        if let CopperItem::Pad { at, hole: None, .. } = item {
            grid.add(*at, id);
        }
    }
    let mut bare_plated = 0usize;
    for hit in hole_hits {
        let mut found = false;
        for id in grid.near(hit.at, &mut tests)? {
            if let Some(CopperItem::Pad {
                at,
                hole,
                plated,
                rotation_deg,
                ..
            }) = board.copper.get_mut(id)
            {
                if hole.is_none() && close(*at, hit.at) {
                    *hole = Some(hole_of(hit.size, hit.turn, *rotation_deg));
                    *plated = hit.plated;
                    found = true;
                }
            }
        }
        if found {
            continue;
        }
        if hit.plated {
            bare_plated = bare_plated.saturating_add(1);
        }
        // A hole with no copper pad is a pad of its own size, as in our IPC-2581 reader.
        // The hit names no net.
        board.nets_stated = false;
        board.copper.push(CopperItem::Pad {
            number: None,
            net: None,
            inner: Vec::new(),
            layer: hit.layer,
            at: hit.at,
            shape: if (hit.size.0 - hit.size.1).abs() < 0.000001 {
                PadShape::Round
            } else {
                PadShape::Oval
            },
            size_x: hit.size.0,
            size_y: hit.size.1,
            bottom: None,
            rotation_deg: if (hit.size.0 - hit.size.1).abs() < 0.000001 {
                0.0
            } else {
                hit.turn
            },
            hole: Some(hole_of(hit.size, hit.turn, hit.turn)),
            plated: hit.plated,
            owner: None,
            tented: [None; 2],
            mask_expansion: [None; 2],
        });
    }
    if bare_plated > 0 {
        notes.push(Note {
            severity: Severity::Info,
            message: format!("ODB++: {bare_plated} plated drill hit(s) match no copper pad; each is a pad of the hole's size and shape"),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hostile_tools_are_errors() {
        for text in [
            "TOOLS {",
            "}",
            "UNITS=INCH",
            "TOOLS {\nTYPE=VIA\nTYPE=VIA\n}",
        ] {
            assert!(tools(text.as_bytes()).is_err(), "{text}");
        }
        for size in ["NaN", "-1"] {
            let text = format!("TOOLS {{\nFINISH_SIZE={size}\nTYPE=VIA\n}}");
            let found = tools(text.as_bytes()).unwrap_or_default();
            assert_eq!((found.tools.len(), found.unusable), (0, 1), "{text}");
        }
        assert!(tools("x".repeat(4097).as_bytes()).is_err());
        assert!(tools(&[255]).is_err());
        assert!(number("1e200").is_err());
        assert!(number("inf").is_err());
    }
}
