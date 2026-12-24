//! Rings that KiCad removes, although copper of the same net needs them.
//!
//! KiCad 10.0.9 removes a ring by connection. A ring that is named in `zone_layer_connections`
//! stays after KiCad fills zones only where a track or zone joins the hole, and without its ring a
//! hole joins only copper that reaches the hole itself. So where copper of the net touches only the
//! ring, we write the rings as a `padstack` instead: each layer keeps its ring, and a layer without
//! one gets copper as large as the hole, which the drill removes. The measurements are in
//! `docs/neutral-format/kicad-writer.md`.
use super::*;
use dutchman_board_core::{Note, Stage};

/// How close two lengths must be to count as equal, in millimeters.
const TOUCH: f64 = 0.0005;

const KEEP: &str = "remove_unused_layers";

/// What a via or pad with named rings says.
struct Held<'t> {
    /// The bytes of the three ring tokens.
    tokens: std::ops::Range<usize>,
    /// The bytes of the number that gives a via its size on `F.Cu`.
    size_at: std::ops::Range<usize>,
    center: Point,
    hole: f64,
    /// How far from the center the ring reaches.
    reach: f64,
    net: &'t str,
    /// The first and last layer of the hole.
    first: u64,
    last: u64,
    /// The layers that keep their ring by name, and those that have a ring at all.
    named: u64,
    ringed: u64,
    shape: Ring<'t>,
}

enum Ring<'t> {
    Via {
        size: &'t str,
        micro: bool,
    },
    /// The `shape` and `size` of a pad and what belongs to them, or none when we cannot repeat it.
    Pad {
        entry: Option<String>,
        drill: &'t str,
    },
}

/// The bytes of `word` in `text`, which it is a part of.
fn span(text: &str, word: &str) -> Option<std::ops::Range<usize>> {
    let start = (word.as_ptr() as usize).checked_sub(text.as_ptr() as usize)?;
    let end = start.checked_add(word.len())?;
    (end <= text.len()).then_some(start..end)
}

/// The bytes from `(remove_unused_layers` to the end of `zone_layer_connections`, with the space
/// before them.
fn token_span(text: &str, list: &[Node]) -> Option<std::ops::Range<usize>> {
    let start = span(text, word(find(list, KEEP)?, 0)?)?
        .start
        .checked_sub(2)?;
    let named = find(list, "zone_layer_connections")?;
    let last = match named.last()? {
        Node::Word(word) => span(text, word)?.end,
        Node::List(_) => return None,
    };
    let end = last.checked_add(text.get(last..)?.find(')')?)?;
    Some(start..end.checked_add(1)?)
}

/// The layers of the rings that are named, and of all the rings.
fn named_rings(list: &[Node], first: u64, last: u64) -> (u64, u64) {
    let named = find(list, "zone_layer_connections").map_or(0, |names| {
        names.iter().skip(1).fold(0, |all, name| match name {
            Node::Word(name) => all | layers(name),
            Node::List(_) => all,
        })
    });
    let ends = find(list, "keep_end_layers").and_then(|l| word(l, 1)) == Some("yes");
    let ends = if ends { first | last } else { 0 };
    (named & !ends, named | ends)
}

fn has_names(list: &[Node]) -> bool {
    find(list, "zone_layer_connections").is_some_and(|names| names.len() > 1)
}

fn via<'t>(text: &str, form: &[Node<'t>]) -> Option<Held<'t>> {
    let ends = find(form, "layers")?;
    let (first, last) = (layers(word(ends, 1)?), layers(word(ends, 2)?));
    let (named, ringed) = named_rings(form, first, last);
    let size = word(find(form, "size")?, 1)?;
    Some(Held {
        tokens: token_span(text, form)?,
        size_at: span(text, size)?,
        center: place(form, "at")?,
        hole: value(form, "drill")? / 2.0,
        reach: value(form, "size")? / 2.0,
        net: net(form),
        first,
        last,
        named,
        ringed,
        shape: Ring::Via {
            size,
            micro: word(form, 1) == Some("micro"),
        },
    })
}

fn pad<'t>(text: &str, form: &[Node<'t>], center: Point) -> Option<Held<'t>> {
    let (named, ringed) = named_rings(form, 1, 1 << BACK);
    let drill = find(form, "drill")?;
    let size = find(form, "size")?;
    let (width, height) = (number(size, 1)?, number(size, 2)?);
    let round = word(drill, 1) != Some("oval") && place(drill, "offset").is_none();
    let shape = word(form, 3)?;
    let ratio = find(form, "roundrect_rratio").and_then(|r| word(r, 1));
    let reach = match shape {
        "circle" | "oval" => width.max(height) / 2.0,
        _ => width.hypot(height) / 2.0,
    };
    let plain = round && find(form, "padstack").is_none() && find(form, "chamfer").is_none();
    let entry = (plain && matches!(shape, "circle" | "oval" | "rect" | "roundrect")).then(|| {
        let mut entry = format!(
            "(shape {shape}) (size {} {})",
            word(size, 1).unwrap_or_default(),
            word(size, 2).unwrap_or_default()
        );
        if let Some(ratio) = ratio {
            entry.push_str(&format!(" (roundrect_rratio {ratio})"));
        }
        entry
    });
    Some(Held {
        tokens: token_span(text, form)?,
        size_at: 0..0,
        center,
        hole: number(drill, 1).unwrap_or(0.0) / 2.0,
        reach,
        net: net(form),
        first: 1,
        last: 1 << BACK,
        named,
        ringed,
        shape: Ring::Pad {
            entry,
            drill: word(drill, 1)?,
        },
    })
}

/// What a layer of a hole has around it.
#[derive(Default)]
struct Around {
    /// Copper of the net touches the ring and not the hole.
    ring_only: bool,
    /// A track or zone reaches the hole, so KiCad keeps the ring.
    joined: bool,
    /// Copper of the net covers the whole ring, so the metal is there without it.
    covered: bool,
}

/// What `settle` changed.
pub(crate) struct Settled {
    /// The smallest hole whose size a via now has as copper on a layer, in KiCad steps.
    pub narrow_via: Option<f64>,
}

/// Looks at every via and pad with named rings, writes a `padstack` where copper needs a ring, and
/// notes the rings that KiCad removes elsewhere. `paths` has one neutral path for each such hole,
/// in the order of the text.
pub(crate) fn settle(
    board: &mut String,
    paths: &[String],
    notes: &mut Vec<Note>,
    meter: &mut WorkMeter,
) -> Result<Settled, Refusal> {
    let mut narrow: Option<f64> = None;
    if paths.is_empty() {
        return Ok(Settled { narrow_via: None });
    }
    let mut edits: Vec<(std::ops::Range<usize>, String)> = Vec::new();
    {
        let text: &str = board;
        let mut parts = Parts::default();
        let mut holes = Vec::new();
        let mut stack: Vec<&str> = Vec::new();
        forms(text, |form| {
            meter.spend(1)?;
            parts.add(form);
            match word(form, 0) {
                Some("layers") => {
                    stack = lists(form)
                        .filter_map(|l| word(l, 1))
                        .filter(|name| name.ends_with(".Cu"))
                        .collect();
                }
                Some("via") if has_names(form) => holes.push(via(text, form)),
                Some("footprint") => {
                    let origin = place(form, "at").unwrap_or_default();
                    let turn = find(form, "at").and_then(|a| number(a, 3)).unwrap_or(0.0);
                    for part in lists(form).filter(|l| word(l, 0) == Some("pad")) {
                        if has_names(part) {
                            let at = turned(place(part, "at").unwrap_or_default(), turn);
                            let center = Point::new(origin.x + at.x, origin.y + at.y);
                            holes.push(pad(text, part, center));
                        }
                    }
                }
                _ => {}
            }
            Ok(())
        })?;
        let around = |p: &Piece| p.edge.bounds().grown(p.half);
        let pieces = BoxIndex::new(parts.pieces.iter().map(around));
        let mut bounds = vec![Bounds::EMPTY; parts.copper.len()];
        for piece in &parts.pieces {
            if let Some(known) = bounds.get_mut(piece.copper) {
                *known = known.with(&around(piece));
            }
        }
        let areas = BoxIndex::new(bounds);
        let mut rings = Rings::default();
        for (hole, path) in holes.into_iter().zip(paths) {
            let Some(hole) = hole else {
                continue;
            };
            let dot = Edge::dot(hole.center);
            let near_box = Bounds::around([hole.center]).grown(hole.reach);
            // The nearest copper of each object, and the nearest edge of its outline.
            let mut found: BTreeMap<usize, (f64, f64)> = BTreeMap::new();
            for place in pieces.near(&near_box, meter)? {
                let Some(piece) = parts.pieces.get(place) else {
                    continue;
                };
                meter.spend(1)?;
                let edge = piece.edge.gap(&dot).0;
                let known = found
                    .entry(piece.copper)
                    .or_insert((f64::INFINITY, f64::INFINITY));
                known.0 = known.0.min(edge - piece.half);
                known.1 = known.1.min(edge + piece.half);
            }
            for place in areas.near(&Bounds::around([hole.center]), meter)? {
                found.entry(place).or_insert((f64::INFINITY, f64::INFINITY));
            }
            let mut seen: BTreeMap<u32, Around> = BTreeMap::new();
            for (place, (mut gap, edge)) in found {
                let Some(copper) = parts.copper.get(place) else {
                    continue;
                };
                // A via or plated pad has rings of its own.
                if hole.net.is_empty()
                    || copper.net != hole.net
                    || copper.hole.is_some()
                    || copper.layers & hole.named == 0
                {
                    continue;
                }
                let filled = !copper.filled.is_empty();
                let inside = filled && parts.covers(copper, hole.center, &mut rings, meter)?;
                // A drawing may cover the ring with its width alone.
                let covered = if inside {
                    edge >= hole.reach - TOUCH
                } else {
                    !filled && -gap >= hole.reach - TOUCH
                };
                if inside {
                    gap = 0.0;
                }
                let zone = matches!(copper.kind, Kind::Fill);
                let track = matches!(copper.kind, Kind::Route);
                let reaches = gap <= hole.hole + TOUCH;
                for layer in 0..u64::BITS {
                    if copper.layers & hole.named & (1 << layer) == 0 {
                        continue;
                    }
                    let known = seen.entry(layer).or_default();
                    known.ring_only |= !zone && !reaches && gap < hole.reach - TOUCH;
                    known.joined |= (zone || track) && reaches;
                    known.covered |= covered;
                }
            }
            let needed = seen.values().any(|a| a.ring_only && !a.joined);
            let lost = (0..u64::BITS)
                .filter(|layer| hole.named & (1 << layer) != 0)
                .any(|layer| !seen.get(&layer).is_some_and(|a| a.joined || a.covered));
            let path = format!("{path}/padstack/layers");
            let mut note = |code: &str, message: &str| {
                notes.push(Note::new(code, Stage::Encode, message).with_path(&path));
            };
            let stacked = needed.then(|| padstack(&hole, &stack)).flatten();
            if let Some((tokens, size, narrowed)) = stacked {
                edits.push((hole.tokens.clone(), tokens));
                if let Some(size) = size {
                    edits.push((hole.size_at.clone(), size));
                }
                if let Some(narrowed) = narrowed {
                    narrow = Some(narrow.map_or(narrowed, |n: f64| n.min(narrowed)));
                }
            } else if needed {
                note(
                    "target.feature_dropped",
                    "Copper of its net touches only a ring of this pad, which KiCad does not \
                     count as joined, and we cannot keep that ring for this pad shape. Check \
                     the connection there",
                );
            } else if lost {
                note(
                    "target.intent_flattened",
                    "KiCad removes these copper rings around the hole when it fills zones, \
                     because no track or zone joins them there. Nothing that was connected gets \
                     cut off",
                );
            }
        }
    }
    if !edits.is_empty() {
        *board = replaced(board, edits);
    }
    Ok(Settled { narrow_via: narrow })
}

/// The text with each of these ranges, none of which overlap, replaced. It is built once: a
/// change in place moves all that follows it, once for every hole.
fn replaced(text: &str, mut edits: Vec<(std::ops::Range<usize>, String)>) -> String {
    edits.sort_by_key(|(range, _)| range.start);
    let mut out = String::with_capacity(text.len());
    let mut done = 0;
    for (range, with) in edits {
        if let (Some(kept), Some(_)) = (text.get(done..range.start), text.get(range.clone())) {
            out.push_str(kept);
            out.push_str(&with);
            done = range.end;
        }
    }
    out.push_str(text.get(done..).unwrap_or_default());
    out
}

/// The tokens that keep every ring of a hole, the new size of a via whose `F.Cu` has none, and the
/// size of the smallest copper a via now has. KiCad saves a layer entry for every copper layer but
/// `F.Cu`, whose copper the hole's own shape gives.
fn padstack(hole: &Held, stack: &[&str]) -> Option<(String, Option<String>, Option<f64>)> {
    let mut entries = String::new();
    let mut narrowed = None;
    let drill_size = hole.hole * 2.0;
    let (start, size) = match &hole.shape {
        Ring::Via { size, micro } => {
            let drill = format!("{}", stored(Point::new(drill_size, 0.0)).x);
            // Layers outside the span keep the via's own size, as KiCad saves them.
            let ringless = |name: &&str| {
                let bit = layers(name);
                hole.ringed & bit == 0 && in_span(hole, stack, name)
            };
            for name in stack.iter().filter(|name| **name != "F.Cu") {
                let own = if ringless(name) {
                    drill.as_str()
                } else {
                    *size
                };
                entries.push_str(&format!(" (layer \"{name}\" (size {own}))"));
            }
            if stack.iter().any(ringless) && !*micro {
                narrowed = Some(steps(drill_size));
            }
            let front = stack.first().is_some_and(&ringless);
            ("", front.then_some(drill))
        }
        Ring::Pad { entry, drill } => {
            let entry = entry.as_ref()?;
            for name in stack.iter().filter(|name| **name != "F.Cu") {
                let own = if hole.ringed & layers(name) != 0 {
                    entry.clone()
                } else {
                    format!("(shape circle) (size {drill} {drill})")
                };
                entries.push_str(&format!(" (layer \"{name}\" {own})"));
            }
            (" (remove_unused_layers no)", None)
        }
    };
    Some((
        format!("{start} (padstack (mode custom){entries})"),
        size,
        narrowed,
    ))
}

/// Whether a layer is one of those that a via goes through.
fn in_span(hole: &Held, stack: &[&str], name: &str) -> bool {
    let place = |bit: u64| stack.iter().position(|n| layers(n) == bit);
    let Some(own) = stack.iter().position(|n| *n == name) else {
        return false;
    };
    let ends = (place(hole.first), place(hole.last));
    matches!(ends, (Some(first), Some(last)) if (first..=last).contains(&own))
}

#[cfg(test)]
mod tests {
    use super::replaced;

    #[test]
    fn edits_in_any_order_are_made_in_one_copy() {
        let edits = vec![
            (8..9, "EIGHT".to_string()),
            (0..2, "a".to_string()),
            (5..5, "+".to_string()),
        ];
        assert_eq!(replaced("0123456789", edits), "a234+567EIGHT9");
        assert_eq!(replaced("0123", Vec::new()), "0123");
    }
}
