//! The job's separate netlist (`netlists/cadnet/netlist`): one line for each pad and via, with its
//! net and its place. `eda/data` names the net of each feature, so this list says the same a second
//! time: we compare the two, and take a net from here only where `eda/data` is silent.
//!
//! A line is `<net> <drill or 0> <x> <y> <side> ...`, where the net is the number of a `$<n> <name>`
//! line and the side is `T` for a pad on the top, `D` for one on the bottom, and `B` for a drilled
//! one. See docs/odbpp/format-notes.md, "The separate netlist".
use super::*;
use board_model::{CopperItem, LayerKind, Point};

/// The most points and names of the list.
const MAX_POINTS: usize = 1_000_000;
/// The most pieces of copper looked at while the points look for theirs.
const MAX_TESTS: usize = 20_000_000;

/// What the list gave.
#[derive(Default)]
struct Tally {
    unread: usize,
    /// Points where there is no pad or via.
    alone: usize,
    /// Points whose copper has another net in `eda/data`.
    other: usize,
    /// Pieces of copper that took their net from here.
    filled: usize,
}

/// One point: the number of its net, its place, and the word for its side.
fn point(line: &str, units: Units) -> Option<(usize, Point, &str)> {
    let mut words = line.split_whitespace();
    let net = words.next()?.parse::<usize>().ok()?;
    let _ = outline::number(words.next()?)?;
    let at = units.point(words.next()?, words.next()?)?;
    let side = words.next().filter(|s| matches!(*s, "T" | "D" | "B"))?;
    Some((net, at, side))
}

/// Compares the list with the nets of `board`, whose pads and vias are read. Returns what to say.
pub(super) fn read(
    tree: &dyn Tree,
    step: &str,
    job: Units,
    board: &mut Board,
) -> Result<Vec<Note>, ReadError> {
    let path = format!("steps/{step}/netlists/cadnet/netlist");
    let Some(bytes) = tree.file(&path, MAX_FEATURE_BYTES)? else {
        return Ok(Vec::new());
    };
    let dropped = |message: String| Note {
        severity: Severity::Dropped,
        message,
    };
    // The file states no unit, so it has the job's.
    let lines = text_lines(&bytes, MAX_FEATURE_BYTES, "cadnet netlist").and_then(|lines| {
        Units::of_file(lines.clone(), job, "the cadnet netlist").map(|u| (lines, u))
    });
    let Ok((lines, units)) = lines else {
        return Ok(vec![dropped(
            "ODB++: the cadnet netlist cannot be read and is omitted".into(),
        )]);
    };
    let copper: Vec<usize> = (0..board.layers.len())
        .filter(|i| {
            board
                .layers
                .get(*i)
                .is_some_and(|l| l.kind == LayerKind::Copper)
        })
        .collect();
    let ends = (copper.first().copied(), copper.last().copied());
    let mut grid = drills::Grid::default();
    for (id, item) in board.copper.iter().enumerate() {
        if let Some((at, _)) = place(item) {
            grid.add(at, id);
        }
    }
    let mut tests = Budget::new(
        MAX_TESTS,
        "too many pads and netlist points at one position",
    );
    let mut names = Budget::new(
        MAX_NET_NAME_BYTES,
        "the netlist repeats too many bytes of net names",
    );
    let mut nets: BTreeMap<usize, &str> = BTreeMap::new();
    let mut tally = Tally::default();
    let mut points = 0usize;
    for line in lines {
        if line.trim().is_empty() || line.starts_with(['#', 'H']) || line.starts_with("UNITS=") {
            continue;
        }
        points = points.saturating_add(1);
        if points > MAX_POINTS {
            return Err(bad("the cadnet netlist has too many lines"));
        }
        if let Some((number, name)) = line.strip_prefix('$').and_then(|l| l.split_once(' ')) {
            match number.parse::<usize>() {
                Ok(number) => {
                    nets.insert(number, name.trim());
                }
                Err(_) => tally.unread = tally.unread.saturating_add(1),
            }
            continue;
        }
        let read = point(line, units)
            .and_then(|(net, at, side)| Some((nets.get(&net).copied()?, at, side)));
        let Some((name, at, side)) = read else {
            tally.unread = tally.unread.saturating_add(1);
            continue;
        };
        let wanted = Some(name).filter(|name| *name != "$NONE$");
        let (mut found, mut agrees) = (false, false);
        let mut silent = Vec::new();
        for id in grid.near(at, &mut tests)? {
            let Some(item) = board.copper.get(id) else {
                continue;
            };
            let Some((center, layer)) = place(item) else {
                continue;
            };
            // A pad on one side is not the one of the other side at the same place.
            let here = match (side, layer) {
                ("T", Some(layer)) => Some(layer) == ends.0,
                ("D", Some(layer)) => Some(layer) == ends.1,
                _ => true,
            };
            if !here || !drills::close(center, at) {
                continue;
            }
            found = true;
            if item.net() == wanted {
                agrees = true;
            } else if item.net().is_none() {
                silent.push(id);
            }
        }
        if !found {
            tally.alone = tally.alone.saturating_add(1);
        } else if let (Some(name), false, false) = (wanted, board.nets_stated, silent.is_empty()) {
            // `eda/data` does not say the net of every piece, and none is named here.
            for id in silent {
                if let Some(net) = board.copper.get_mut(id).and_then(net_of) {
                    *net = Some(names.copy(name)?);
                    tally.filled = tally.filled.saturating_add(1);
                }
            }
        } else if !agrees {
            tally.other = tally.other.saturating_add(1);
        }
    }
    let mut notes = Vec::new();
    for (count, what) in [
        (
            tally.unread,
            "record(s) of the cadnet netlist cannot be read and are omitted",
        ),
        (
            tally.alone,
            "point(s) of the cadnet netlist lie at no pad or via and are omitted",
        ),
        (
            tally.other,
            "point(s) of the cadnet netlist name another net than the layout; the net of the \
             layout is kept and the other one is omitted",
        ),
    ] {
        if count > 0 {
            notes.push(dropped(format!("ODB++: {count} {what}")));
        }
    }
    if tally.filled > 0 {
        notes.push(Note {
            severity: Severity::Info,
            message: format!(
                "ODB++: {} pad(s) and via(s) have their net from the cadnet netlist, since the \
                 layout does not say it",
                tally.filled
            ),
        });
    }
    Ok(notes)
}

/// The place of a pad or a via, and the layer of a pad without a hole.
fn place(item: &CopperItem) -> Option<(Point, Option<usize>)> {
    match item {
        CopperItem::Pad {
            at, layer, hole, ..
        }
        | CopperItem::PolygonPad {
            at, layer, hole, ..
        } => Some((*at, hole.is_none().then_some(*layer))),
        CopperItem::Via { at, .. } => Some((*at, None)),
        CopperItem::Track { .. } | CopperItem::TrackArc { .. } | CopperItem::Region { .. } => None,
    }
}

/// The net of a pad or a via, to be set.
fn net_of(item: &mut CopperItem) -> Option<&mut Option<String>> {
    match item {
        CopperItem::Pad { net, .. }
        | CopperItem::PolygonPad { net, .. }
        | CopperItem::Via { net, .. } => Some(net),
        CopperItem::Track { .. } | CopperItem::TrackArc { .. } | CopperItem::Region { .. } => None,
    }
}
